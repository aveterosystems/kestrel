//! A body for one footprint, as triangles where they belong.

use ecad_model::Footprint;
use ecad_step::{Mesh, Piece as Coloured, Vertex};
use glam::{DAffine3, DVec3};

use super::carving::{carved, reach};
use super::feet::feet;
use super::pins::{Plan, named, pin};
use super::shaping::{Triangle, triangles, turned};
use super::{Body, Figure, Form, Material, PinKind, Row, Shape};

/// The most copies of all solids and cuts together, so that a slip in a count doesn't fill the memory.
const COPIES: usize = 600;

/// See the [module](self). Its places are those of a model: millimetres with y up.
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub pieces: Vec<Piece>,
}

/// Something of one shape and material, as often as it is there.
#[derive(Clone, Debug)]
pub struct Piece {
    /// Such as "Solid 2, a white box".
    pub name: String,
    pub material: Material,
    pub(super) triangles: Vec<Triangle>,
    pub(super) copies: Vec<DVec3>,
    /// The pad of each copy, for pins, and where the copy lies on it.
    pub(super) pads: Vec<(String, Option<Plan>)>,
    /// A plain cylinder by its heights and radii, and where its axis stands.
    pub(super) turned: Option<(Vec<[f64; 2]>, DAffine3)>,
}

impl Built {
    /// Builds the solids, and pins on the pads of a footprint. The error says which one can't be, and why.
    pub fn of(body: &Body, footprint: &Footprint) -> Result<Self, String> {
        let mut built = Self::default();
        for (i, solid) in body.solids.iter().enumerate() {
            let name = format!("Solid {}, a {} {}", i + 1, solid.material.name(), form(&solid.shape));
            let wrong = |why: String| format!("{name}: {why}");
            let mut shape = triangles(&solid.shape).map_err(wrong)?;
            let mut cuts = vec![];
            for (k, cut) in solid.cuts.iter().enumerate() {
                let wrong = |why: String| format!("{name}, cut {}: {why}", k + 1);
                let one = triangles(&cut.shape).map_err(wrong)?;
                let moved = |by: &DVec3| {
                    one.iter()
                        .map(|t| Triangle {
                            at: t.at.map(|p| p + by),
                            ..*t
                        })
                        .collect()
                };
                cuts.extend(copies(&cut.rows).map_err(wrong)?.iter().map(moved));
            }
            if !cuts.is_empty() {
                shape = carved(&shape, &cuts);
            }
            if shape.is_empty() {
                return Err(wrong("its cuts leave nothing of it.".into()));
            }
            built.pieces.push(Piece {
                material: solid.material,
                triangles: shape,
                copies: copies(&solid.rows).map_err(wrong)?,
                pads: vec![],
                turned: cuts.is_empty().then(|| turned(&solid.shape)).flatten(),
                name,
            });
        }
        built.stand(body, footprint)?;
        Ok(built)
    }

    /// Adds the pins.
    fn stand(&mut self, body: &Body, footprint: &Footprint) -> Result<(), String> {
        let feet = feet(footprint);
        let [low, high] = self.reach(|_| true);
        // Without a solid the pins are bent away from the middle of the pads.
        let plan = match self.pieces.is_empty() {
            true => [[0.0; 2]; 2],
            false => [[low.x, -high.y], [high.x, -low.y]],
        };
        let mut taken = vec![];
        for (i, pins) in body.pins.iter().enumerate() {
            let numbers = named(pins, &feet).map_err(|why| format!("Pins {}: {why}", i + 1))?;
            taken.push(numbers);
        }
        for (i, pins) in body
            .pins
            .iter()
            .enumerate()
            .filter(|(_, pins)| pins.kind != PinKind::Without)
        {
            let is_for = |number: &String| match taken[i].is_empty() {
                true => !taken.iter().flatten().any(|other| other == number),
                false => taken[i].contains(number),
            };
            let mut shapes: Vec<(Shape, Piece)> = vec![];
            for foot in feet.iter().filter(|foot| is_for(&foot.number)) {
                let wrong = |why: String| format!("Pins {}: {why}", i + 1);
                let made = pin(pins, foot, plan).map_err(wrong)?;
                let mut shape = made.shape;
                let [x, y] = [0, 1].map(|axis| std::mem::take(&mut shape.at[axis]).mm());
                let at = DVec3::new(x, -y, 0.0);
                let pad = (foot.number.clone(), made.foot);
                if let Some((_, piece)) = shapes.iter_mut().find(|(known, _)| *known == shape) {
                    piece.copies.push(at);
                    piece.pads.push(pad);
                    continue;
                }
                let piece = Piece {
                    name: format!("Pins {}", i + 1),
                    material: pins.material,
                    triangles: triangles(&shape).map_err(wrong)?,
                    copies: vec![at],
                    pads: vec![pad],
                    turned: turned(&shape),
                };
                shapes.push((shape, piece));
            }
            self.pieces.extend(shapes.into_iter().map(|(_, piece)| piece));
        }
        Ok(())
    }

    /// The room that some of the pieces take, from the lowest corner to the highest.
    pub(super) fn reach(&self, is_in: impl Fn(&Piece) -> bool) -> [DVec3; 2] {
        let mut all = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        for piece in self.pieces.iter().filter(|piece| is_in(piece)) {
            let [low, high] = reach(&piece.triangles);
            for at in &piece.copies {
                all = [all[0].min(low + at), all[1].max(high + at)];
            }
        }
        all
    }

    /// All of it for a 3D view, which takes it as a model with no offset, turn or scale.
    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        for piece in &self.pieces {
            mesh.pieces.extend(piece.copies.iter().map(|at| piece.coloured(*at)));
        }
        mesh.faces = mesh.pieces.iter().map(|piece| piece.indices.len() / 3).sum();
        mesh
    }
}

impl Piece {
    pub(super) fn is_pin(&self) -> bool {
        !self.pads.is_empty()
    }

    /// One copy of it.
    pub(super) fn coloured(&self, by: DVec3) -> Coloured {
        let vertices = self.triangles.iter().flat_map(|t| {
            (0..3).map(|i| Vertex {
                at: (t.at[i] + by).as_vec3().to_array(),
                normal: t.normal[i].as_vec3().to_array(),
            })
        });
        Coloured {
            colour: self.material.colour(),
            vertices: vertices.collect(),
            indices: (0..self.triangles.len() as u32 * 3).collect(),
        }
    }
}

fn form(shape: &Shape) -> &'static str {
    match shape.form {
        Form::Box => "box",
        Form::Cylinder => "cylinder",
        Form::Outline(_) => "outline",
    }
}

/// Where the copies of something are from the first, with y up.
fn copies(rows: &[Row]) -> Result<Vec<DVec3>, String> {
    let mut all = vec![DVec3::ZERO];
    for row in rows {
        if row.count == 0 || row.count.saturating_mul(all.len()) > COPIES {
            return Err(format!("it needs 1 to {COPIES} copies."));
        }
        let [x, y, z] = row.step.map(Figure::mm);
        let step = DVec3::new(x, -y, z);
        if row.count > 1 && step.length() < 1e-6 {
            return Err("its copies lie in each other. Give the step from one to the next.".into());
        }
        all = (0..row.count)
            .flat_map(|i| all.iter().map(move |at| at + step * i as f64))
            .collect();
    }
    Ok(all)
}

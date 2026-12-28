//! Boxes, cylinders and balls as coloured triangles, in millimetres with z up from the board.
//! Every shape is a stack of rings joined side by side, closed at both ends.

use std::f64::consts::TAU;

use ecad_step::{Colour, Mesh, Piece, Vertex};
use glam::DVec3;

/// The colours of the look in `design/mockup/generic-models.html`, chosen so that the 3D view tells metal from
/// plastic by colour alone (see `shape/stuff.rs`).
pub mod colour {
    use ecad_step::Colour;

    /// Matte black moulding.
    pub const BODY: Colour = [0.137, 0.141, 0.153, 1.0];
    /// The pin 1 mark, a shade lighter than the body.
    pub const MARK: Colour = [0.3, 0.31, 0.33, 1.0];
    pub const GREY: Colour = [0.275, 0.282, 0.302, 1.0];
    pub const TIN: Colour = [0.8, 0.812, 0.826, 1.0];
    pub const GOLD: Colour = [0.847, 0.706, 0.361, 1.0];
    pub const CERAMIC: Colour = [0.75, 0.635, 0.52, 1.0];
    pub const RESISTOR: Colour = [0.169, 0.173, 0.184, 1.0];
    pub const WHITE: Colour = [0.906, 0.894, 0.863, 1.0];
    /// The band of a diode and the stripe of an electrolytic.
    pub const BAND: Colour = [0.604, 0.627, 0.651, 1.0];
    pub const HOLE: Colour = [0.047, 0.047, 0.055, 1.0];
    pub const SUBSTRATE: Colour = [0.227, 0.29, 0.2, 1.0];
    /// The solder resist of a module's board.
    pub const BOARD: Colour = [0.07, 0.16, 0.24, 1.0];
    /// The glass under a liquid crystal, with no board.
    pub const GLASS_EDGE: Colour = [0.55, 0.62, 0.6, 1.0];
    pub const SLEEVE: Colour = [0.173, 0.188, 0.212, 1.0];
    /// The tape around a winding, and the coating of a resettable fuse.
    pub const TAPE: Colour = [0.82, 0.62, 0.14, 1.0];
    /// The plastic of a blade fuse.
    pub const ORANGE: Colour = [0.84, 0.42, 0.12, 1.0];
    pub const COPPER: Colour = [0.704, 0.27, 0.083, 1.0];
    /// The housing of a terminal block.
    pub const GREEN: Colour = [0.18, 0.42, 0.27, 1.0];
    /// The housing of TE's Micro-MaTch.
    /// Cermet trimmers and their like.
    pub const BLUE: Colour = [0.09, 0.27, 0.55, 1.0];
    pub const RED: Colour = [0.66, 0.13, 0.11, 1.0];
    pub const GLASS: Colour = [0.85, 0.9, 0.92, 0.4];
}

/// A shape being built, one piece for each colour.
#[derive(Default)]
pub struct Solid {
    pieces: Vec<Piece>,
    /// The boxes and cylinders in it as they were asked for.
    plain: Vec<Plain>,
}

/// A box or a cylinder by the room it takes, for whoever goes on from a model by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plain {
    pub colour: Colour,
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// The axis it is raised along, from 0 for x to 2 for z.
    pub along: usize,
    pub is_round: bool,
    /// How far its edges are cut back.
    pub chamfer: f64,
}

impl Plain {
    /// It after a turn and a move, or nothing where it no longer lies along the axes.
    fn put(&self, place: impl Fn([f32; 3]) -> [f32; 3], turn: impl Fn([f32; 3]) -> [f32; 3]) -> Option<Self> {
        let axis = |of: usize| {
            let way = turn(std::array::from_fn(|i| if i == of { 1.0 } else { 0.0 }));
            (0..3).find(|i| way[*i].abs() > 0.9999)
        };
        let [_, _, along] = [
            axis((self.along + 1) % 3)?,
            axis((self.along + 2) % 3)?,
            axis(self.along)?,
        ];
        // The corners are kept in single precision, which would show in the sizes.
        let put = |at: [f64; 3]| place(at.map(|v| v as f32)).map(|v| (f64::from(v) * 1e4).round() / 1e4);
        let (a, b) = (put(self.min), put(self.max));
        Some(Self {
            min: std::array::from_fn(|i| a[i].min(b[i])),
            max: std::array::from_fn(|i| a[i].max(b[i])),
            along,
            ..*self
        })
    }
}

impl Solid {
    /// What was built.
    pub fn mesh(self) -> Mesh {
        let faces = self.pieces.iter().map(|p| p.indices.len() / 3).sum();
        Mesh {
            pieces: self.pieces,
            faces,
            failed: 0,
        }
    }

    /// Its boxes and cylinders. What has another shape is not among them.
    pub fn plain(&self) -> &[Plain] {
        &self.plain
    }

    /// Each triangle with its colour, for checks.
    pub fn triangles(&self) -> impl Iterator<Item = (Colour, [[f32; 3]; 3])> + '_ {
        self.pieces.iter().flat_map(|p| {
            let corner = |i: &u32| p.vertices[*i as usize].at;
            p.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(move |t| (p.colour, t.each_ref().map(corner)))
        })
    }

    /// A box between two corners.
    pub fn cuboid(&mut self, colour: Colour, min: [f64; 3], max: [f64; 3]) {
        let ring = rectangle(
            [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0],
            [max[0] - min[0], max[1] - min[1]],
        );
        self.loft(colour, &[(min[2], ring.clone()), (max[2], ring)], false);
        self.note(colour, min, max, false, 0.0);
    }

    fn note(&mut self, colour: Colour, min: [f64; 3], max: [f64; 3], is_round: bool, chamfer: f64) {
        self.plain.push(Plain {
            colour,
            min,
            max,
            along: 2,
            is_round,
            chamfer,
        });
    }

    /// A moulded body with its top and bottom edges cut back by `bevel`, `size` wide around `centre`.
    pub fn moulded(&mut self, colour: Colour, centre: [f64; 2], size: [f64; 2], z: [f64; 2], bevel: f64) {
        let bevel = bevel
            .min(size[0] / 4.0)
            .min(size[1] / 4.0)
            .min((z[1] - z[0]) / 3.0)
            .max(0.0);
        let inner = rectangle(centre, [size[0] - 2.0 * bevel, size[1] - 2.0 * bevel]);
        let outer = rectangle(centre, size);
        let rings = [
            (z[0], inner.clone()),
            (z[0] + bevel, outer.clone()),
            (z[1] - bevel, outer),
            (z[1], inner),
        ];
        self.loft(colour, &rings, false);
        let at = |way: f64, z: f64| [centre[0] + way * size[0] / 2.0, centre[1] + way * size[1] / 2.0, z];
        self.note(colour, at(-1.0, z[0]), at(1.0, z[1]), false, bevel);
    }

    /// An upright cylinder, or a cone when the radii differ.
    pub fn cylinder(&mut self, colour: Colour, centre: [f64; 2], radius: [f64; 2], z: [f64; 2]) {
        let rings = [(z[0], circle(centre, radius[0])), (z[1], circle(centre, radius[1]))];
        self.loft(colour, &rings, true);
        let wide = radius[0].max(radius[1]);
        let at = |way: f64, z: f64| [centre[0] + way * wide, centre[1] + way * wide, z];
        let chamfer = (radius[0] - radius[1]).abs().min(z[1] - z[0]);
        self.note(colour, at(-1.0, z[0]), at(1.0, z[1]), true, chamfer);
    }

    /// An upright tube between an inner and an outer radius.
    pub fn tube(&mut self, colour: Colour, [inner, outer]: [f64; 2], z: [f64; 2]) {
        let ring = |radius: f64, z: f64| (z, circle([0.0, 0.0], radius));
        let rings = [
            ring(outer, z[0]),
            ring(outer, z[1]),
            ring(inner, z[1]),
            ring(inner, z[0]),
            ring(outer, z[0]),
        ];
        let piece = self.piece(colour);
        for pair in rings.windows(2) {
            band(piece, &pair[0], &pair[1], true);
        }
    }

    /// The same shape moved by `by`.
    pub fn moved(mut self, by: [f64; 3]) -> Self {
        for vertex in self.pieces.iter_mut().flat_map(|p| &mut p.vertices) {
            for (at, by) in vertex.at.iter_mut().zip(by) {
                *at += by as f32;
            }
        }
        for plain in &mut self.plain {
            for (axis, by) in by.into_iter().enumerate() {
                plain.min[axis] += by;
                plain.max[axis] += by;
            }
        }
        self
    }

    /// Adds what was built upright laid down: its z runs along x, its x along y and its y up, or, when `across`, its z
    /// runs along y, its y along x and its x up.
    pub fn lay(&mut self, upright: Self, across: bool) {
        let turn = |[x, y, z]: [f32; 3]| if across { [y, z, x] } else { [z, x, y] };
        self.add(upright, turn, turn);
    }

    /// Adds what was built opening upwards laid on its back, `at` in y and z: it opens towards negative y, and its y
    /// points up.
    pub fn tip(&mut self, upright: Self, at: [f64; 2]) {
        let mut laid = Self::default();
        let turn = |[x, y, z]: [f32; 3]| [x, -z, y];
        laid.add(upright, turn, turn);
        self.join(laid.moved([0.0, at[0], at[1]]));
    }

    /// Adds another shape as it is.
    pub fn join(&mut self, other: Self) {
        self.add(other, |at| at, |normal| normal);
    }

    /// Adds another shape with its corners put through `place`, which has to turn and move without mirroring, and its
    /// normals through `turn`.
    pub fn add(&mut self, other: Self, place: impl Fn([f32; 3]) -> [f32; 3], turn: impl Fn([f32; 3]) -> [f32; 3]) {
        self.plain
            .extend(other.plain.iter().filter_map(|plain| plain.put(&place, &turn)));
        for from in other.pieces {
            let piece = self.piece(from.colour);
            let first = piece.vertices.len() as u32;
            piece.vertices.extend(from.vertices.iter().map(|v| Vertex {
                at: place(v.at),
                normal: turn(v.normal),
            }));
            piece.indices.extend(from.indices.iter().map(|i| first + i));
        }
    }

    /// A block of `size` around the middle with a rectangular hole at each crossing of `[xs, ys]`, `half` as wide.
    pub fn pierced(&mut self, colour: Colour, size: [f64; 2], at: [&[f64]; 2], half: [f64; 2], z: [f64; 2]) {
        let bars = |axis: usize| {
            let mut from = -size[axis] / 2.0;
            let mut bars = vec![];
            for middle in at[axis] {
                bars.push([from, middle - half[axis]]);
                from = middle + half[axis];
            }
            bars.push([from, size[axis] / 2.0]);
            bars.retain(|[a, b]| b - a > 0.01);
            bars
        };
        let (across, along) = (bars(0), bars(1));
        for [a, b] in &along {
            self.cuboid(colour, [-size[0] / 2.0, *a, z[0]], [size[0] / 2.0, *b, z[1]]);
        }
        for y in at[1] {
            for [a, b] in &across {
                self.cuboid(colour, [*a, y - half[1], z[0]], [*b, y + half[1], z[1]]);
            }
        }
    }

    /// A block of `size` around the middle with a round hole through it from below to above, `at` its middle.
    pub fn bored(&mut self, colour: Colour, size: [f64; 2], at: [f64; 2], radius: f64, z: [f64; 2]) {
        let inner = circle(at, radius);
        // Each corner of the hole meets the point of the rim that lies the same way, and the nearest ones its corners.
        let mut rim: Vec<[f64; 2]> = inner
            .iter()
            .map(|p| {
                let way = [p[0] - at[0], p[1] - at[1]];
                let far = |i: usize| {
                    let edge = way[i].signum() * size[i] / 2.0 - at[i];
                    if way[i].abs() < 1e-9 { f64::MAX } else { edge / way[i] }
                };
                let far = far(0).min(far(1));
                [at[0] + way[0] * far, at[1] + way[1] * far]
            })
            .collect();
        for corner in rectangle([0.0, 0.0], size) {
            let away = |p: &[f64; 2]| (p[0] - corner[0]).hypot(p[1] - corner[1]);
            if let Some(nearest) = rim.iter_mut().min_by(|a, b| away(a).total_cmp(&away(b))) {
                *nearest = corner;
            }
        }
        let rings = [
            (z[0], rim.clone(), false),
            (z[1], rim.clone(), false),
            (z[1], inner.clone(), true),
            (z[0], inner, false),
            (z[0], rim, false),
        ];
        let piece = self.piece(colour);
        for pair in rings.windows(2) {
            let (low, high) = ((pair[0].0, pair[0].1.clone()), (pair[1].0, pair[1].1.clone()));
            band(piece, &low, &high, pair[0].2);
        }
    }

    /// A ball, or the top half of one when `half`.
    pub fn ball(&mut self, colour: Colour, centre: [f64; 3], radius: f64, half: bool) {
        let bands = 8;
        let from = if half { bands / 2 } else { 0 };
        let rings: Vec<_> = (from..=bands)
            .map(|i| {
                let angle = std::f64::consts::PI * (i as f64 / bands as f64 - 0.5);
                let r = (radius * angle.cos()).max(radius * 1e-3);
                (centre[2] + radius * angle.sin(), circle([centre[0], centre[1]], r))
            })
            .collect();
        self.loft(colour, &rings, true);
    }

    /// A strip of the side of an upright cylinder, between two angles in radians, open at its edges.
    pub fn strip(&mut self, colour: Colour, radius: f64, angles: [f64; 2], z: [f64; 2]) {
        let steps = 8;
        let arc: Vec<[f64; 2]> = (0..=steps)
            .map(|i| {
                let angle = angles[0] + (angles[1] - angles[0]) * i as f64 / steps as f64;
                [radius * angle.cos(), radius * angle.sin()]
            })
            .collect();
        let piece = self.piece(colour);
        for i in 0..steps {
            let (a, b) = (arc[i], arc[i + 1]);
            let normal = |p: [f64; 2]| DVec3::new(p[0], p[1], 0.0).normalize_or(DVec3::X);
            let first = piece.vertices.len() as u32;
            let corners = [(a, z[0]), (b, z[0]), (b, z[1]), (a, z[1])];
            piece
                .vertices
                .extend(corners.map(|(p, h)| vertex(DVec3::new(p[0], p[1], h), normal(p))));
            piece.indices.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
        }
    }

    /// Rings of equal length joined side by side, closed at the first and the last. Each ring goes round
    /// anticlockwise seen from above. `smooth` shades across the sides, as for a round shape.
    pub fn loft(&mut self, colour: Colour, rings: &[(f64, Vec<[f64; 2]>)], smooth: bool) {
        let piece = self.piece(colour);
        for pair in rings.windows(2) {
            band(piece, &pair[0], &pair[1], smooth);
        }
        if let (Some(first), Some(last)) = (rings.first(), rings.last()) {
            cap(piece, first, -1.0);
            cap(piece, last, 1.0);
        }
    }

    pub fn piece(&mut self, colour: Colour) -> &mut Piece {
        let at = match self.pieces.iter().position(|p| p.colour == colour) {
            Some(at) => at,
            None => {
                self.pieces.push(Piece {
                    colour,
                    ..Default::default()
                });
                self.pieces.len() - 1
            }
        };
        &mut self.pieces[at]
    }
}

/// The corners of a rectangle, anticlockwise.
pub fn rectangle(centre: [f64; 2], size: [f64; 2]) -> Vec<[f64; 2]> {
    let [x, y] = [size[0] / 2.0, size[1] / 2.0];
    let [cx, cy] = centre;
    vec![[cx - x, cy - y], [cx + x, cy - y], [cx + x, cy + y], [cx - x, cy + y]]
}

/// A circle as a ring, anticlockwise.
pub fn circle(centre: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    let sides = 24;
    (0..sides)
        .map(|i| {
            let angle = TAU * i as f64 / sides as f64;
            [centre[0] + radius * angle.cos(), centre[1] + radius * angle.sin()]
        })
        .collect()
}

/// The sides between two rings.
pub(super) fn band(piece: &mut Piece, low: &(f64, Vec<[f64; 2]>), high: &(f64, Vec<[f64; 2]>), smooth: bool) {
    let n = low.1.len().min(high.1.len());
    let point = |ring: &(f64, Vec<[f64; 2]>), i: usize| {
        let [x, y] = ring.1[i % n];
        DVec3::new(x, y, ring.0)
    };
    let normal = |i: usize| {
        let (a, b, c) = (point(low, i), point(low, i + 1), point(high, i));
        // At a point the side rises from the next corner instead.
        let up = if a.distance(c) > 1e-9 {
            c - a
        } else {
            point(high, i + 1) - b
        };
        (b - a).cross(up).normalize_or(DVec3::Z)
    };
    let faces: Vec<DVec3> = (0..n).map(normal).collect();
    for i in 0..n {
        let (left, right) = if smooth {
            let before = faces[(i + n - 1) % n];
            let after = faces[(i + 1) % n];
            (
                (before + faces[i]).normalize_or(faces[i]),
                (faces[i] + after).normalize_or(faces[i]),
            )
        } else {
            (faces[i], faces[i])
        };
        let first = piece.vertices.len() as u32;
        let corners = [
            (point(low, i), left),
            (point(low, i + 1), right),
            (point(high, i + 1), right),
            (point(high, i), left),
        ];
        piece.vertices.extend(corners.map(|(p, normal)| vertex(p, normal)));
        piece.indices.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
    }
}

/// A flat end, facing down when `way` is below zero. Its ring may have corners that turn in.
fn cap(piece: &mut Piece, ring: &(f64, Vec<[f64; 2]>), way: f64) {
    let first = piece.vertices.len() as u32;
    piece.vertices.extend(ring.1.iter().map(|p| cap_point(*p, ring.0, way)));
    for [a, b, c] in super::ears::triangles(&ring.1) {
        let (b, c) = if way > 0.0 { (b, c) } else { (c, b) };
        piece.indices.extend([a, b, c].map(|i| first + i));
    }
}

/// A corner of a flat end at a height, which faces up or down.
pub(super) fn cap_point([x, y]: [f64; 2], z: f64, way: f64) -> Vertex {
    vertex(DVec3::new(x, y, z), DVec3::new(0.0, 0.0, way))
}

fn vertex(p: DVec3, normal: DVec3) -> Vertex {
    Vertex {
        at: p.as_vec3().to_array(),
        normal: normal.as_vec3().to_array(),
    }
}

#[test]
fn a_bored_block_is_open_through_its_hole_and_closed_around_it() {
    let mut solid = Solid::default();
    solid.bored(colour::BODY, [6.0, 4.0], [0.5, 0.0], 1.0, [0.0, 2.0]);
    let volume: f64 = solid
        .triangles()
        .map(|(_, t)| {
            let [a, b, c] = t.map(|p| glam::Vec3::from(p).as_dvec3());
            a.dot(b.cross(c)) / 6.0
        })
        .sum();
    // A circle of 24 sides is a little smaller than a round one.
    let hole = 12.0 * (TAU / 24.0).sin();
    assert!((volume - 2.0 * (24.0 - hole)).abs() < 1e-3, "{volume}");
}

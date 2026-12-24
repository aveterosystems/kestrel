//! Reads the solids in a STEP file (AP203, AP214, AP242) as coloured triangles, for looking at.
//!
//! [`Model::new`] reads the file and [`Model::mesh`] cuts it into triangles as fine as asked for.
//! Faces it cannot make sense of are left out and counted.

mod curve;
mod face;
mod parse;
mod surface;
mod tree;

use std::{collections::HashMap, fmt};

use face::{Edges, Triangles};
use glam::DAffine3;
use parse::File;

/// Red, green, blue and strength from 0 to 1, as a colour picker gives them.
pub type Colour = [f32; 4];

/// What a file without colours gets.
pub const PLAIN: Colour = [0.7, 0.7, 0.7, 1.0];

/// Lengths are in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub at: [f32; 3],
    /// Straight up from the surface.
    pub normal: [f32; 3],
}

/// Triangles of one colour, anticlockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub colour: Colour,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub pieces: Vec<Piece>,
    pub faces: usize,
    /// Faces that were left out.
    pub failed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a STEP file at all.
    WrongKind,
    /// It has no solids or surfaces.
    Empty,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WrongKind => "This is not a STEP file.",
            Self::Empty => "This STEP file has no solids in it.",
        })
    }
}

impl std::error::Error for Error {}

/// A solid or a shell, where it stands and what colour it has.
struct Body {
    faces: Vec<u32>,
    colour: Option<Colour>,
    /// How many millimetres one unit of the file is.
    unit: f64,
    /// In the file's units.
    places: Vec<DAffine3>,
}

pub struct Model<'a> {
    file: File<'a>,
    bodies: Vec<Body>,
    /// Colours of faces that have their own.
    colours: HashMap<u32, Colour>,
}

impl<'a> Model<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, Error> {
        let start = &data[..data.len().min(256)];
        if !start.windows(12).any(|w| w == b"ISO-10303-21") {
            return Err(Error::WrongKind);
        }
        let mut file = File::new(data);
        file.angle = tree::angle(&file);
        let (bodies, colours) = tree::bodies(&file);
        if bodies.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Self { file, bodies, colours })
    }

    /// Cuts every face into triangles that stray no more than `tolerance` millimetres from it.
    pub fn mesh(&self, tolerance: f64) -> Mesh {
        let mut out = Mesh::default();
        let mut by_colour: HashMap<[u32; 4], usize> = HashMap::new();
        for body in &self.bodies {
            let mut edges = Edges::new();
            for &id in &body.faces {
                out.faces += 1;
                let mut one = Triangles::default();
                let done = face::face(&self.file, id, &mut edges, tolerance / body.unit, &mut one);
                if done.is_none() {
                    out.failed += 1;
                    continue;
                }
                let colour = self.colours.get(&id).copied().or(body.colour).unwrap_or(PLAIN);
                let piece = *by_colour.entry(colour.map(f32::to_bits)).or_insert_with(|| {
                    out.pieces.push(Piece {
                        colour,
                        ..Default::default()
                    });
                    out.pieces.len() - 1
                });
                let piece = &mut out.pieces[piece];
                for place in &body.places {
                    let first = piece.vertices.len() as u32;
                    piece.vertices.extend(one.points.iter().map(|(p, n)| Vertex {
                        at: (place.transform_point3(*p) * body.unit).as_vec3().to_array(),
                        normal: place.transform_vector3(*n).as_vec3().to_array(),
                    }));
                    piece.indices.extend(one.indices.iter().map(|i| first + i));
                }
            }
        }
        out.pieces.retain(|p| !p.indices.is_empty());
        out
    }
}

//! A STEP file, ready to be cut into triangles.

use std::collections::HashMap;
use std::fmt;

use crate::assembly::{self, Body};
use crate::face::{self, Edges, Triangles};
use crate::file::File;
use crate::mesh::{Colour, Mesh, PLAIN, Piece, Vertex};

/// Why a file cannot be shown.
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

/// The solids of a file, not yet cut up.
pub struct Model<'a> {
    file: File<'a>,
    bodies: Vec<Body>,
    /// Colours of faces that have their own.
    colours: HashMap<u32, Colour>,
}

impl<'a> Model<'a> {
    /// Reads the file and finds what is in it.
    pub fn new(data: &'a [u8]) -> Result<Self, Error> {
        let start = &data[..data.len().min(256)];
        if !start.windows(12).any(|w| w == b"ISO-10303-21") {
            return Err(Error::WrongKind);
        }
        let mut file = File::new(data);
        file.angle = assembly::angle(&file);
        let (bodies, colours) = assembly::bodies(&file);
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
                out.pieces[piece].add(&one, body);
            }
        }
        out.pieces.retain(|p| !p.indices.is_empty());
        out
    }
}

impl Piece {
    /// Adds the triangles of one face wherever the body stands.
    fn add(&mut self, face: &Triangles, body: &Body) {
        for place in &body.places {
            let first = self.vertices.len() as u32;
            self.vertices.extend(face.points.iter().map(|(p, n)| Vertex {
                at: (place.transform_point3(*p) * body.unit).as_vec3().to_array(),
                normal: place.transform_vector3(*n).as_vec3().to_array(),
            }));
            self.indices.extend(face.indices.iter().map(|i| first + i));
        }
    }
}

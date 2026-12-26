//! Reads the solids in a STEP file (AP203, AP214, AP242) as coloured triangles, for looking at, and writes an
//! assembly of solids and of other STEP files' parts into one (AP214).
//!
//! [`Model::new`] reads the file and [`Model::mesh`] cuts it into triangles as fine as asked for.
//! Faces it cannot make sense of are left out and counted. [`Writer`] makes a file.
//!
//! In reading order:
//!
//! - `model` is a file opened for looking at, and `mesh` the triangles it becomes.
//! - `file` reads the text into records, and `assembly` finds the solids among them, with their
//!   places and colours.
//! - `frame`, `spline`, `curve` and `surface` are the geometry that faces are made of.
//! - `face` turns one face into triangles.
//! - `write` puts solids, triangles and the parts of other files together into a new file.

mod assembly;
mod curve;
mod face;
mod file;
mod frame;
mod mesh;
mod model;
mod spline;
mod surface;
mod write;

pub use mesh::{Colour, Mesh, PLAIN, Piece, Vertex};
pub use model::{Error, Model};
pub use write::{Part, Writer};

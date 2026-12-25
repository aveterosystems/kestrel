//! A part's 3D model as small as the graphics card can take it, at several levels of detail.
//!
//! - `add`: makes one level of a mesh
//! - `stuff`: tells what a surface is made of
//! - `disk`: a shape as bytes for the cache, and back

mod add;
mod disk;
mod stuff;
#[cfg(test)]
pub(crate) use stuff::Stuff;
#[cfg(test)]
mod tests;

use std::ops::Range;

use bytemuck::{Pod, Zeroable};

pub use disk::hash;

/// How fine each level is, in millimetres.
const FINE: [f64; 3] = [0.004, 0.02, 0.08];
/// The last level is the third with corners this far apart joined, in millimetres.
const JOINED: f32 = 0.3;
/// How many levels of detail there are.
pub const LEVELS: usize = 4;
/// How far each level strays from the real shape, in millimetres.
pub const STRAY: [f32; LEVELS] = [0.004, 0.02, 0.08, 0.3];

/// 16 bytes: a place in the box of the shape, straight up, what it is made of, and its colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Pod, Zeroable)]
pub struct Corner {
    pub at: [u16; 3],
    /// As in [`stuff::Stuff`].
    pub stuff: u16,
    pub normal: [i8; 4],
    pub colour: [u8; 4],
}

/// A model that is ready for the graphics card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// Its box, in millimetres.
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub corners: Vec<Corner>,
    /// Triangles of every level, one level after the other.
    pub indices: Vec<u32>,
    /// For each level the triangles that hide what is behind them, then those that let light through.
    pub levels: [[Range<u32>; 2]; LEVELS],
}

impl Shape {
    /// Reads the solids of a STEP file.
    pub fn read(data: &[u8]) -> Result<Self, ecad_step::Error> {
        let model = ecad_step::Model::new(data)?;
        let meshes = FINE.map(|t| model.mesh(t));
        let mut out = Self {
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
            ..Default::default()
        };
        for v in meshes.iter().flat_map(|m| &m.pieces).flat_map(|p| &p.vertices) {
            out.min = [0, 1, 2].map(|i| out.min[i].min(v.at[i]));
            out.max = [0, 1, 2].map(|i| out.max[i].max(v.at[i]));
        }
        if out.min[0] > out.max[0] {
            return Err(ecad_step::Error::Empty);
        }
        for (level, mesh) in meshes.iter().enumerate() {
            out.add(level, mesh, 0.0);
        }
        out.add(LEVELS - 1, &meshes[FINE.len() - 1], JOINED);
        Ok(out)
    }

    /// A plain box, for a part that has no model.
    pub fn block(min: [f32; 3], max: [f32; 3], colour: ecad_step::Colour) -> Self {
        let mut piece = ecad_step::Piece {
            colour,
            ..Default::default()
        };
        for axis in 0..3 {
            for up in [false, true] {
                let first = piece.vertices.len() as u32;
                let mut normal = [0.0; 3];
                normal[axis] = if up { 1.0 } else { -1.0 };
                for k in 0..4 {
                    let mut at = if up { max } else { min };
                    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                    at[a] = if (k == 1 || k == 2) == up { max[a] } else { min[a] };
                    at[b] = if k >= 2 { max[b] } else { min[b] };
                    piece.vertices.push(ecad_step::Vertex { at, normal });
                }
                piece.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            }
        }
        let mesh = ecad_step::Mesh {
            pieces: vec![piece],
            faces: 6,
            failed: 0,
        };
        Self::built(&mesh).unwrap_or_default()
    }

    /// A shape made in code, plain enough to need one level of detail for all. `None` when it is empty.
    pub fn built(mesh: &ecad_step::Mesh) -> Option<Self> {
        let mut out = Self {
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
            ..Default::default()
        };
        for v in mesh.pieces.iter().flat_map(|p| &p.vertices) {
            out.min = [0, 1, 2].map(|i| out.min[i].min(v.at[i]));
            out.max = [0, 1, 2].map(|i| out.max[i].max(v.at[i]));
        }
        if out.min[0] > out.max[0] {
            return None;
        }
        out.add(0, mesh, 0.0);
        let all = out.levels[0].clone();
        out.levels = std::array::from_fn(|_| all.clone());
        Some(out)
    }

    /// Where a corner is, in millimetres.
    pub fn place(&self, c: &Corner) -> [f32; 3] {
        [0, 1, 2].map(|i| self.min[i] + (self.max[i] - self.min[i]) * c.at[i] as f32 / 65535.0)
    }
}

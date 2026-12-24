//! Makes one level of detail from a mesh.

use std::{collections::HashMap, ops::Range};

use ecad_step::{Mesh, Piece, Vertex};

use super::{Corner, Shape, stuff::stuff};

/// Corners that are there already, by what they are and by the cell they lie in.
#[derive(Default)]
struct Known {
    corners: HashMap<Corner, u32>,
    cells: HashMap<Cell, u32>,
}

/// A place, which way it looks and its colour. Sides that look different ways stay apart, or a small box would lose
/// its corners.
type Cell = ([i32; 3], [i8; 4], [u8; 4]);

impl Shape {
    /// Adds a mesh as one level. With `join` above zero, corners in one cell of that size become one.
    pub(super) fn add(&mut self, level: usize, mesh: &Mesh, join: f32) {
        let mut known = Known::default();
        for clear in [false, true] {
            let from = self.indices.len() as u32;
            for piece in mesh.pieces.iter().filter(|p| (p.colour[3] < 0.99) == clear) {
                self.add_piece(piece, join, &mut known);
            }
            if join > 0.0 {
                self.drop_doubles(from as usize);
            }
            self.levels[level][clear as usize] = Range {
                start: from,
                end: self.indices.len() as u32,
            };
        }
    }

    fn add_piece(&mut self, piece: &Piece, join: f32, known: &mut Known) {
        let made = stuff(piece.colour) as u16;
        let colour = piece.colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let mut places = Vec::with_capacity(piece.vertices.len());
        for vertex in &piece.vertices {
            let corner = self.corner(vertex, made, colour);
            let corners = &mut self.corners;
            let mut add = || {
                *known.corners.entry(corner).or_insert_with(|| {
                    corners.push(corner);
                    corners.len() as u32 - 1
                })
            };
            places.push(if join == 0.0 {
                add()
            } else {
                let cell = vertex.at.map(|x| (x / join).round() as i32);
                let way = corner.normal.map(|n| (n as f32 / 90.0).round() as i8);
                *known.cells.entry((cell, way, colour)).or_insert_with(add)
            });
        }
        for t in piece.indices.as_chunks::<3>().0 {
            let t = t.map(|i| places[i as usize]);
            if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                self.indices.extend(t);
            }
        }
    }

    /// A corner as the graphics card takes it, with its place as a share of the shape's box.
    fn corner(&self, vertex: &Vertex, stuff: u16, colour: [u8; 4]) -> Corner {
        let at = [0, 1, 2].map(|i| {
            let wide = self.max[i] - self.min[i];
            let share = if wide > 0.0 {
                (vertex.at[i] - self.min[i]) / wide
            } else {
                0.0
            };
            (share.clamp(0.0, 1.0) * 65535.0).round() as u16
        });
        let [x, y, z] = vertex.normal.map(|n| (n.clamp(-1.0, 1.0) * 127.0).round() as i8);
        Corner {
            at,
            stuff,
            normal: [x, y, z, 0],
            colour,
        }
    }

    /// Joining corners leaves many triangles in the same place.
    fn drop_doubles(&mut self, from: usize) {
        let mut all: Vec<[u32; 3]> = self.indices[from..].as_chunks::<3>().0.to_vec();
        all.iter_mut().for_each(|t| t.sort_unstable());
        all.sort_unstable();
        all.dedup();
        self.indices.truncate(from);
        self.indices.extend(all.into_iter().flatten());
    }
}

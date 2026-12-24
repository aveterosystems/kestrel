//! Which squares of the grid hold copper, and what light brings to each.

use ecad_model::*;
use rayon::prelude::*;

use super::field::Field;
use crate::board::Scene;

/// The filled areas of the lit nets, all on one grid.
pub(super) struct Areas {
    pub field: Field,
    /// Whether each square holds copper, layer after layer.
    pub filled: Vec<bool>,
}

impl Areas {
    /// `fills` are places in the scene's. `None` when they are all empty.
    pub fn new(scene: &Scene, fills: &[usize]) -> Option<Self> {
        let outline = |i: usize| {
            let (z, f) = scene.fills[i].zone;
            &scene.board.zones[z as usize].fills[f as usize].outline
        };
        let bounds = Rect::around(fills.iter().flat_map(|&i| outline(i)).copied());
        if bounds.is_empty() {
            return None;
        }
        let field = Field::new(bounds, fills.iter().map(|&i| scene.fills[i].layer).collect());
        let mut filled = vec![false; field.layers.len() * field.squares()];
        filled
            .par_chunks_mut(field.squares())
            .zip(&field.layers)
            .for_each(|(out, l)| {
                let mine = fills.iter().filter(|&&i| scene.fills[i].layer == *l);
                field.raster(&mine.map(|&i| outline(i)).collect::<Vec<_>>(), out);
            });
        Some(Self { field, filled })
    }

    /// The square at a place, on any layer that has copper there.
    pub fn at(&self, p: Point) -> Option<usize> {
        let cell = self.field.cell(p);
        let all = (0..self.field.layers.len()).filter_map(|l| self.field.id(l, cell));
        all.into_iter().find(|&id| self.filled[id])
    }

    /// Squares with copper beside one of them, and how far they are.
    pub fn beside(&self, id: usize) -> impl Iterator<Item = (usize, u64)> {
        let f = &self.field;
        let (layer, rest) = (id / f.squares(), (id % f.squares()) as i64);
        let (x, y) = (rest % f.size[0], rest / f.size[0]);
        let around = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
        around.into_iter().filter_map(move |(dx, dy)| {
            let to = f.id(layer, [x + dx, y + dy]).filter(|&to| self.filled[to])?;
            let slant = if dx != 0 && dy != 0 {
                std::f64::consts::SQRT_2
            } else {
                1.0
            };
            Some((to, (f.square as f64 * slant) as u64))
        })
    }

    /// The finished grid. `share` says how far light has to come to a square, from 0 to 1.
    pub fn finish(self, share: impl Fn(usize, Point) -> f64) -> Field {
        let Self { mut field, filled } = self;
        let f = &field;
        let [w, h] = f.size;
        let value = |layer: usize, [x, y]: [i64; 2]| {
            // Squares beside copper take its value, so blending across an edge does not go dark.
            const NEAR: [[i64; 2]; 9] = [
                [0, 0],
                [-1, 0],
                [1, 0],
                [0, -1],
                [0, 1],
                [-1, -1],
                [1, -1],
                [-1, 1],
                [1, 1],
            ];
            let near = NEAR.into_iter().map(|[i, j]| [x + i, y + j]);
            let found = near.filter_map(|at| Some((at, f.id(layer, at)?)));
            let ([i, j], id) = found.into_iter().find(|&(_, id)| filled[id])?;
            Some((share(id, f.middle(i, j)) * 255.0) as u8)
        };
        let rows = (0..f.layers.len()).flat_map(|layer| (0..h).map(move |y| (layer, y)));
        let all = rows.flat_map(|(layer, y)| (0..w).map(move |x| (layer, [x, y])));
        field.data = all.map(|(layer, at)| value(layer, at).unwrap_or(255)).collect();
        field
    }
}

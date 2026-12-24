//! Making a mesh from the outlines of some copper.

use std::collections::HashSet;

use ecad_model::Point;

use super::moments::{FULL, moments};
use super::pieces::{Openings, openings, pieces};
use super::splitting::{Leaf, Look, Splitter, look};
use super::{Cell, Clip, Hint, Key, Sheet, Sizes, Square};

impl Sheet {
    /// A mesh of the copper inside `rings`, fine enough for `sizes` and `hints`, with the squares
    /// in `split` split once more.
    pub(crate) fn new(rings: &[Vec<Point>], sizes: Sizes, hints: &[Hint], split: &HashSet<Key>) -> Self {
        let clip = Clip::new(rings);
        if clip.points.is_empty() {
            return Self::default();
        }
        let root = root_square(&clip, sizes);
        let leaves = Splitter { root, sizes, split }.leaves(clip, hints);

        let mut sheet = Self {
            root: Some(root),
            ..Default::default()
        };
        let mut open: Vec<Openings> = Vec::with_capacity(leaves.len());
        for leaf in leaves {
            sheet.add_cells(Square::of(root, leaf.key), leaf, &mut open);
        }
        sheet.connect(&open);
        sheet
    }

    /// Adds a cell for each piece of copper in a square.
    fn add_cells(&mut self, s: Square, leaf: Leaf, open: &mut Vec<Openings>) {
        let busy = leaf.clip.as_ref().is_some_and(|c| matches!(look(c, s), Look::Busy));
        let parts: Vec<Option<Clip>> = match leaf.clip {
            Some(c) if busy => pieces(c, s).into_iter().map(Some).collect(),
            c => vec![c],
        };
        for clip in parts {
            let m = clip.as_ref().map_or(FULL, |c| moments(c, s));
            // Specks far below any real copper would only spoil the arithmetic.
            if m[0] < 1e-9 {
                continue;
            }
            open.push(openings(clip.as_ref(), s));
            self.codes.push(leaf.key.code());
            self.cells.push(Cell {
                key: leaf.key,
                moments: m,
                nodes: [0; 4],
                clip: clip.map(Box::new),
            });
        }
    }
}

/// The square that holds the whole mesh.
fn root_square(clip: &Clip, sizes: Sizes) -> Square {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &clip.points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    // Powers of two of the largest square, so that a finer mesh splits a coarser one exactly.
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0);
    // Whole nanometres, so that every corner of every square is an exact number and the same
    // line has the same place from both sides.
    let mut side = sizes.largest.round().max(1.0);
    while side < extent * 1.01 {
        side *= 2.0;
    }
    // Off centre by an odd share, so that board grids seldom run along the sides of squares.
    let slack = |k: usize| (lo[k] - (side - (hi[k] - lo[k])) * 0.381_966).round();
    Square {
        min: [slack(0), slack(1)],
        side,
    }
}

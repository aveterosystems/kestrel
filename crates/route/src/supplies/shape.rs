//! From cells to an outline with few corners.

use ecad_model::Point;

use super::cells::{Cell, Cells};

/// A step in an edge that is no deeper than this, in cells, is straightened.
const STEP: i32 = 2;

impl Cells {
    /// Without small steps in its edges: each is filled where there is room, or else cut off if `may_be` allows the rest.
    pub fn without_steps(mut self, free: &Cells, may_be: impl Fn(&Cells) -> bool) -> Self {
        let mut corners = self.corners();
        while let Some(better) = self.steps(&corners).into_iter().find_map(|(outside, inside)| {
            let is_free = outside.and(free) == outside;
            let filled = is_free.then(|| self.or(&outside));
            let cut = || Some(self.without(&inside)).filter(&may_be);
            let better = filled.or_else(cut)?;
            (better.corners().len() < corners.len()).then_some(better)
        }) {
            corners = better.corners();
            self = better;
        }
        self
    }

    /// For each small step, what lies in its corner outside and what sticks out inside.
    fn steps(&self, corners: &[Cell]) -> Vec<(Self, Self)> {
        let count = corners.len();
        let corner = |n: usize| corners[n % count];
        let way = |a: Cell, b: Cell| ((b.0 - a.0).signum(), (b.1 - a.1).signum());
        let steps = (0..count).filter_map(|n| {
            let [a, b, c, d] = [0, 1, 2, 3].map(|k| corner(n + k));
            let is_small = (c.0 - b.0).abs() + (c.1 - b.1).abs() <= STEP;
            if !is_small || way(a, b) != way(c, d) {
                return None;
            }
            let (before, after) = (self.between(a, c), self.between(b, d));
            let ((x, y), (next_x, next_y)) = (way(a, b), way(b, c));
            let is_to_the_right = x * next_y - y * next_x > 0;
            Some(if is_to_the_right {
                (after, before)
            } else {
                (before, after)
            })
        });
        steps.collect()
    }

    /// The cells of the box between two corners of the grid.
    fn between(&self, a: Cell, b: Cell) -> Self {
        let mut cells = Self::none(self.sheet);
        let down = a.1.min(b.1)..a.1.max(b.1);
        cells.put(down.flat_map(|y| (a.0.min(b.0)..a.0.max(b.0)).map(move |x| (x, y))));
        cells
    }

    /// With gaps of up to `gap` cells between them filled where there is room.
    pub fn closed(&self, gap: i32, free: &Cells) -> Self {
        let by = (gap + 1) / 2;
        // Shrinking from the edge of the sheet would take away what lies at it.
        let grown = self.grown(by);
        let mut filled = Self::none(self.sheet);
        for cell in free.all() {
            let near = (-by..=by).flat_map(|dy| (-by..=by).map(move |dx| (cell.0 + dx, cell.1 + dy)));
            let is_filled = near.into_iter().all(|near| !self.sheet.has(near) || grown.has(near));
            filled.set(cell, is_filled);
        }
        self.or(&filled)
    }

    /// Without what is narrower than `wide` cells.
    pub fn opened(&self, wide: i32) -> Self {
        // A square of even size has no middle, so each cell stands for one with its corner there.
        let sheet = self.sheet;
        let mut out = Self::none(sheet);
        for (x, y) in self.all() {
            let square = (y..y + wide).flat_map(|y| (x..x + wide).map(move |x| (x, y)));
            if square.clone().all(|cell| self.has(cell)) {
                out.put(square);
            }
        }
        out
    }

    /// The line round the first piece, in order. Holes in it are left out.
    pub fn outline(&self) -> Vec<Point> {
        let corners = self.corners().into_iter();
        corners.map(|corner| self.sheet.corner(corner)).collect()
    }

    /// The corners of that line on the grid, with the piece on the right.
    fn corners(&self) -> Vec<Cell> {
        let Some(first) = self.all().next() else {
            return Vec::new();
        };
        let piece = self.joined_to([first]);
        // Along the sides from its uppermost cell on the left.
        let (mut at, mut way) = (first, 0);
        let mut corners = Vec::new();
        loop {
            // The cells ahead on the left and on the right of a corner of the grid, for each way.
            let (left, right) = match way {
                0 => ((at.0, at.1 - 1), (at.0, at.1)),
                1 => ((at.0, at.1), (at.0 - 1, at.1)),
                2 => ((at.0 - 1, at.1), (at.0 - 1, at.1 - 1)),
                _ => ((at.0 - 1, at.1 - 1), (at.0, at.1 - 1)),
            };
            let turned = match (piece.has(left), piece.has(right)) {
                (true, _) => (way + 3) % 4,
                (false, false) => (way + 1) % 4,
                (false, true) => way,
            };
            if turned != way || corners.is_empty() {
                if corners.first() == Some(&at) && corners.len() > 1 {
                    return corners;
                }
                corners.push(at);
                way = turned;
            }
            let (dx, dy) = [(1, 0), (0, 1), (-1, 0), (0, -1)][way as usize];
            at = (at.0 + dx, at.1 + dy);
        }
    }
}

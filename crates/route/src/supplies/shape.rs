//! From cells to an outline with few corners.

use ecad_model::Point;

use super::cells::{Cell, Cells};

/// So much of an edge that sticks out, or steps back, is cut off to straighten it, in cells.
const CUT: i32 = 2;
/// So many cells are filled for each corner less.
const FILL: usize = 30;

/// What changing one edge would do.
struct Straightened {
    /// The cells that it adds or takes away.
    cells: Cells,
    is_filled: bool,
    count: usize,
}

impl Cells {
    /// With as few corners as it takes: steps, notches and tabs in its edges are filled where there is room, or else cut
    /// off if they are small and `may_be` allows the rest. The smallest change comes first.
    pub fn with_few_corners(mut self, free: &Cells, may_be: impl Fn(&Cells) -> bool) -> Self {
        let mut corners = self.corners();
        loop {
            let mut changes = self.changes(&corners);
            changes.sort_by_key(|change| (change.count, !change.is_filled));
            let better = changes.into_iter().find_map(|change| {
                let better = match change.is_filled {
                    true => (change.cells.and(free) == change.cells).then(|| self.or(&change.cells)),
                    false => Some(self.without(&change.cells)).filter(&may_be),
                }?;
                let saved = corners.len().checked_sub(better.corners().len())?;
                let is_worth_it = saved > 0 && (!change.is_filled || change.count <= saved * FILL);
                is_worth_it.then_some(better)
            });
            let Some(better) = better else { return self };
            corners = better.corners();
            self = better;
        }
    }

    /// For each edge between two corners, what lies in the step, notch or tab that it is part of.
    fn changes(&self, corners: &[Cell]) -> Vec<Straightened> {
        let count = corners.len();
        let corner = |n: usize| corners[n % count];
        let way = |a: Cell, b: Cell| ((b.0 - a.0).signum(), (b.1 - a.1).signum());
        let length = |a: Cell, b: Cell| (b.0 - a.0).abs() + (b.1 - a.1).abs();
        let mut changes = Vec::new();
        let mut put = |cells: Cells, is_filled: bool, depth: i32| {
            let count = cells.all().count();
            if is_filled || depth <= CUT {
                changes.push(Straightened {
                    cells,
                    is_filled,
                    count,
                });
            }
        };
        for n in 0..count {
            let [a, b, c, d] = [0, 1, 2, 3].map(|k| corner(n + k));
            let ((x, y), (next_x, next_y)) = (way(a, b), way(b, c));
            // The piece is on the right.
            let is_to_the_right = x * next_y - y * next_x > 0;
            if way(a, b) == way(c, d) {
                let (before, after) = (self.between(a, c), self.between(b, d));
                let (outside, inside) = if is_to_the_right {
                    (after, before)
                } else {
                    (before, after)
                };
                put(outside, true, 0);
                put(inside, false, length(b, c));
            } else {
                let depth = length(a, b).min(length(c, d));
                let cells = self.between((b.0 - x * depth, b.1 - y * depth), c);
                put(cells, !is_to_the_right, depth);
            }
        }
        changes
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

#[cfg(test)]
mod tests {
    use ecad_model::{MM, Rect};

    use super::super::cells::Sheet;
    use super::*;

    fn cells(boxes: &[[i32; 4]]) -> Cells {
        let mut cells = Cells::none(Sheet::over(Rect::around([
            Point::default(),
            Point::new(20 * MM, 20 * MM),
        ])));
        for &[left, top, right, bottom] in boxes {
            cells.put((top..bottom).flat_map(|y| (left..right).map(move |x| (x, y))));
        }
        cells
    }

    #[test]
    fn a_step_is_filled_where_there_is_room_and_cut_off_where_there_is_none() {
        let stepped = cells(&[[0, 0, 10, 4], [0, 4, 6, 6]]);
        let plain = |free: &Cells| stepped.clone().with_few_corners(free, |_| true);
        assert_eq!(plain(&cells(&[[0, 0, 20, 20]])), cells(&[[0, 0, 10, 6]]));
        assert_eq!(plain(&stepped), cells(&[[0, 0, 10, 4]]));
        // What is cut off may be a pad.
        let kept = stepped.clone().with_few_corners(&stepped, |_| false);
        assert_eq!(kept, stepped);
    }
}

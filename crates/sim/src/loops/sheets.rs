//! Copper laid on a grid: which squares have some, and how wide it is where it passes from one to the next.

use ecad_model::Point;

use crate::copper::Outlines;

/// Where the squares lie on the board, in nanometres.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub corner: [f64; 2],
    pub side: f64,
    /// Columns and rows.
    pub count: [usize; 2],
}

/// A side between two squares that copper passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Opening {
    /// The square to its left, or above it.
    pub square: u32,
    /// Whether it leads down to the next row, and not to the next column.
    pub down: bool,
    /// The share of the side that is copper.
    pub width: f64,
}

/// Copper on less than this share of a side does not count. It carries next to nothing, and rounding makes such slivers.
const SLIVER: f64 = 0.02;

impl Frame {
    /// The square that holds a place, if one does.
    pub fn square_at(&self, at: Point) -> Option<u32> {
        let along = |axis: usize, v: i64| ((v as f64 - self.corner[axis]) / self.side).floor();
        let (column, row) = (along(0, at.x), along(1, at.y));
        let is_inside = |v: f64, axis: usize| v >= 0.0 && v < self.count[axis] as f64;
        (is_inside(column, 0) && is_inside(row, 1)).then(|| row as u32 * self.count[0] as u32 + column as u32)
    }

    /// The middle of a square.
    pub fn middle(&self, square: u32) -> [f64; 2] {
        let place = [square as usize % self.count[0], square as usize / self.count[0]];
        [0, 1].map(|k| self.corner[k] + (place[k] as f64 + 0.5) * self.side)
    }

    /// The squares whose middles are inside some outlines.
    pub fn squares_in(&self, outlines: &Outlines) -> Vec<u32> {
        let mut out = vec![];
        for (row, runs) in self.runs(outlines, 1, 0.5).into_iter().enumerate() {
            for (from, to) in runs {
                let first = (from - 0.5).ceil().max(0.0) as usize;
                let last = ((to - 0.5).ceil().max(0.0) as usize).min(self.count[0]);
                out.extend((first..last).map(|column| (row * self.count[0] + column) as u32));
            }
        }
        out
    }

    /// Every side that some copper passes.
    pub fn openings(&self, outlines: &Outlines) -> Vec<Opening> {
        let [columns, rows] = self.count;
        let mut out = vec![];
        for (down, across) in [(false, rows), (true, columns)] {
            let lines = self.runs(outlines, usize::from(down), 1.0);
            // The last line is the edge of the grid.
            for (line, runs) in lines
                .iter()
                .enumerate()
                .take(self.count[usize::from(down)].saturating_sub(1))
            {
                let mut widths: Vec<(usize, f64)> = vec![];
                for &(from, to) in runs {
                    let (from, to) = (from.max(0.0), to.min(across as f64));
                    let mut at = from;
                    while at < to {
                        let next = (at.floor() + 1.0).min(to);
                        match widths.last_mut() {
                            Some((place, width)) if *place == at.floor() as usize => *width += next - at,
                            _ => widths.push((at.floor() as usize, next - at)),
                        }
                        at = next;
                    }
                }
                let wide = widths.into_iter().filter(|(_, width)| *width > SLIVER);
                out.extend(wide.map(|(place, width)| {
                    let (column, row) = if down { (place, line) } else { (line, place) };
                    Opening {
                        square: (row * columns + column) as u32,
                        down,
                        width,
                    }
                }));
            }
        }
        out
    }

    /// Where straight lines through the squares are on copper, in squares from the corner: a line for each column, or
    /// for each row, `share` of a side past its beginning.
    fn runs(&self, outlines: &Outlines, axis: usize, share: f64) -> Vec<Vec<(f64, f64)>> {
        let place = |p: &Point| {
            let p = [p.x as f64, p.y as f64];
            [0, 1].map(|k| (p[k] - self.corner[k]) / self.side)
        };
        let count = self.count[axis];
        let mut crossings: Vec<Vec<f64>> = vec![vec![]; count];
        for ring in outlines {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (a, b) = (place(a), place(b));
                let (low, high) = (a[axis].min(b[axis]) - share, a[axis].max(b[axis]) - share);
                // Lines from the lower end on, and before the upper one, so that a corner counts once.
                let first = low.ceil().max(0.0) as usize;
                let last = (high.ceil().max(0.0) as usize).min(count);
                for (line, crossings) in crossings.iter_mut().enumerate().take(last).skip(first) {
                    let way = (line as f64 + share - a[axis]) / (b[axis] - a[axis]);
                    crossings.push(a[1 - axis] + way * (b[1 - axis] - a[1 - axis]));
                }
            }
        }
        let pairs = crossings.into_iter().map(|mut all| {
            all.sort_unstable_by(f64::total_cmp);
            all.as_chunks::<2>().0.iter().map(|two| (two[0], two[1])).collect()
        });
        pairs.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_boards::slab;

    #[test]
    fn sides_know_how_wide_the_copper_on_them_is() {
        let frame = Frame {
            corner: [0.0; 2],
            side: 1e6,
            count: [4, 3],
        };
        // From 0.5 to 2.5 mm across, and from 0.75 to 2 mm down.
        let found = frame.openings(&vec![slab(0.5, 0.75, 2.5, 2.0)]);
        let opening = |column: u32, row: u32, down: bool, width: f64| Opening {
            square: row * 4 + column,
            down,
            width,
        };
        let wanted = [
            opening(0, 0, false, 0.25),
            opening(0, 1, false, 1.0),
            opening(1, 0, false, 0.25),
            opening(1, 1, false, 1.0),
            opening(0, 0, true, 0.5),
            opening(1, 0, true, 1.0),
            opening(2, 0, true, 0.5),
        ];
        assert_eq!(found, wanted);
        assert_eq!(frame.squares_in(&vec![slab(0.6, 0.0, 2.6, 0.9)]), [1, 2]);
        assert_eq!(frame.square_at(Point::mm(3.5, 2.5)), Some(11));
        assert_eq!(frame.square_at(Point::mm(4.5, 2.5)), None);
    }

    /// A hole takes away the copper inside it.
    #[test]
    fn a_hole_leaves_no_way_through() {
        let frame = Frame {
            corner: [0.0; 2],
            side: 5e5,
            count: [12, 12],
        };
        let mut hole = slab(2.0, 2.0, 4.0, 4.0);
        hole.reverse();
        let found = frame.openings(&vec![slab(0.0, 0.0, 6.0, 6.0), hole]);
        let has = |column: u32, row: u32| found.iter().any(|o| o.square == row * 12 + column);
        assert!(has(1, 1) && !has(5, 5) && !has(6, 6) && has(9, 9));
    }
}

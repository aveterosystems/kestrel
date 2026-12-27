//! How much there is in any area of the paper, in one step: a summed-area table (F. C. Crow, "Summed-area tables for
//! texture mapping", SIGGRAPH 1984).

use crate::squares::{Area, Cell};

/// A table that tells how much there is in any area in one step.
#[derive(Clone, Debug)]
pub(super) struct Sums {
    size: Cell,
    /// The part of the paper it knows.
    known: Area,
    sums: Vec<i32>,
}

impl Sums {
    pub fn of(size: Cell, known: Area, value: impl Fn(Cell) -> i32) -> Self {
        let known = Area {
            min: Cell::new(known.min.x.max(2), known.min.y.max(2)),
            max: Cell::new(known.max.x.min(size.x - 3), known.max.y.min(size.y - 3)),
        };
        let wide = known.size().x as usize + 1;
        let mut sums = vec![0; wide * (known.size().y as usize + 1)];
        for (n, y) in (known.min.y..=known.max.y).enumerate() {
            let mut row = 0;
            for (k, x) in (known.min.x..=known.max.x).enumerate() {
                row += value(Cell::new(x, y));
                sums[(n + 1) * wide + k + 1] = sums[n * wide + k + 1] + row;
            }
        }
        Self { size, known, sums }
    }

    /// Whether an area is on the paper, with a little room around it.
    pub fn holds(&self, area: Area) -> bool {
        let last = self.size - Cell::new(4, 4);
        area.min.x > 3 && area.min.y > 3 && area.max.x < last.x && area.max.y < last.y
    }

    /// The sum over an area. What sticks out over the edge is left out.
    pub fn over(&self, area: Area) -> i32 {
        let size = self.known.size();
        let clip = |v: i32, most: i32| v.clamp(0, most) as usize;
        let (left, right) = (
            clip(area.min.x - self.known.min.x, size.x),
            clip(area.max.x + 1 - self.known.min.x, size.x),
        );
        let (top, bottom) = (
            clip(area.min.y - self.known.min.y, size.y),
            clip(area.max.y + 1 - self.known.min.y, size.y),
        );
        let wide = size.x as usize + 1;
        let at = |x: usize, y: usize| self.sums[y * wide + x];
        at(right, bottom) + at(left, top) - at(left, bottom) - at(right, top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_what_counting_gives() {
        let area = |x, y, to_x, to_y| Area {
            min: Cell::new(x, y),
            max: Cell::new(to_x, to_y),
        };
        let value = |cell: Cell| (cell.x * 7 + cell.y * 3) % 5;
        let sums = Sums::of(Cell::new(30, 30), area(0, 5, 20, 40), value);
        for some in [area(2, 5, 2, 5), area(4, 6, 11, 19), area(2, 5, 20, 27)] {
            assert_eq!(sums.over(some), some.cells().map(value).sum::<i32>());
        }
        assert_eq!(sums.over(area(25, 25, 60, 60)), 0);
        assert!(sums.holds(area(4, 4, 25, 25)) && !sums.holds(area(4, 4, 26, 25)));
    }
}

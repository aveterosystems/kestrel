//! The grid that things are placed on.

use crate::{Nm, Point};

/// Squares of one size that start from a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    /// From one line to the next. 0 for no grid, where every place is on it.
    pub step: Nm,
    pub origin: Point,
}

impl Grid {
    /// The point of the grid that is nearest to a place.
    pub fn nearest(self, at: Point) -> Point {
        let step = self.step.max(1);
        let near = |v: Nm| (v + step / 2).div_euclid(step) * step;
        let from = at - self.origin;
        self.origin + Point::new(near(from.x), near(from.y))
    }
}

impl From<Nm> for Grid {
    /// A grid that starts at the corner of the page.
    fn from(step: Nm) -> Self {
        let origin = Point::ZERO;
        Self { step, origin }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_go_to_the_nearest_point_of_the_grid() {
        let at = |x, y| Grid::from(100).nearest(Point::new(x, y));
        assert_eq!(at(149, 151), Point::new(100, 200));
        assert_eq!(at(-149, -151), Point::new(-100, -200));
        assert_eq!(at(0, -30), Point::ZERO);
        let grid = Grid {
            step: 100,
            origin: Point::new(1030, -20),
        };
        assert_eq!(grid.nearest(Point::new(1170, 10)), Point::new(1130, -20));
        assert_eq!(grid.nearest(Point::new(0, -100)), Point::new(30, -120));
        assert_eq!(grid.nearest(grid.origin), grid.origin);
        let none = Grid { step: 0, ..grid };
        assert_eq!(none.nearest(Point::new(7, 9)), Point::new(7, 9));
    }
}

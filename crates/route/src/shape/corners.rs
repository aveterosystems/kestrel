//! The kinds of corners a route can have, and the plain ways between two places.

use ecad_model::Point;

use super::Heading;

/// How the legs of a route meet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corners {
    /// Legs go in the eight directions of 45 degrees.
    #[default]
    FortyFive,
    /// The same, with an arc in each corner that has room for one.
    Rounded,
    /// Legs go sideways, or up and down.
    Ninety,
    /// Legs go straight to where they lead.
    Free,
}

/// A way from one place to another with at most one corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Way {
    pub from: Point,
    pub corner: Option<Point>,
    pub to: Point,
}

impl Way {
    pub fn legs(self) -> impl Iterator<Item = (Point, Point)> {
        let middle = self.corner.unwrap_or(self.to);
        [(self.from, middle), (middle, self.to)]
            .into_iter()
            .filter(|(a, b)| a != b)
    }

    /// The directions it starts and ends in. `None` when it goes nowhere.
    pub fn headings(self) -> Option<(Heading, Heading)> {
        let mut legs = self.legs();
        let (a, b) = legs.next()?;
        let first = Heading::of(a, b);
        Some((first, legs.next().map_or(first, |(a, b)| Heading::of(a, b))))
    }

    pub fn length(self) -> f64 {
        self.legs().map(|(a, b)| a.distance(b)).sum()
    }
}

impl Corners {
    /// The shortest ways from one place to another when nothing is in between: one that is straight, or
    /// two with a corner. Of the two, the first starts along an axis and the second does not, or the
    /// first goes sideways first where all legs are along an axis.
    pub(crate) fn ways(self, from: Point, to: Point) -> [Option<Way>; 2] {
        let way = |corner| Some(Way { from, corner, to });
        let d = to - from;
        let (wide, high) = (d.x.abs(), d.y.abs());
        match self {
            Self::Free => [way(None), None],
            Self::Ninety if wide == 0 || high == 0 => [way(None), None],
            Self::Ninety => [way(Some(Point::new(to.x, from.y))), way(Some(Point::new(from.x, to.y)))],
            _ if wide == 0 || high == 0 || wide == high => [way(None), None],
            _ => {
                let short = wide.min(high);
                let slant = Point::new(d.x.signum() * short, d.y.signum() * short);
                [way(Some(to - slant)), way(Some(from + slant))]
            }
        }
    }

    /// The length of the shortest way when nothing is in between.
    pub(crate) fn distance(self, a: Point, b: Point) -> f64 {
        let (x, y) = ((a.x - b.x).abs() as f64, (a.y - b.y).abs() as f64);
        match self {
            Self::Free => x.hypot(y),
            Self::Ninety => x + y,
            _ => x.max(y) + (std::f64::consts::SQRT_2 - 1.0) * x.min(y),
        }
    }

    /// What a turn of so many degrees costs, where the plain turn of this kind costs one.
    pub(crate) fn turn_cost(self, degrees: f64) -> f64 {
        const SHARP: f64 = 12.0;
        const BACK: f64 = 20.0;
        match self {
            _ if degrees < 0.2 => 0.0,
            _ if degrees > 136.0 => BACK,
            _ if degrees > 91.0 => SHARP,
            Self::Ninety => 1.0,
            Self::Free => 0.3 + degrees / 60.0,
            _ if degrees > 46.0 => 4.0,
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_ways_have_one_exact_corner() {
        let (a, b) = (Point::new(1, 2), Point::new(11, -1));
        let corner = |c: Corners| c.ways(a, b).map(|w| w.and_then(|w| w.corner));
        let p = |x, y| Some(Point::new(x, y));
        assert_eq!(corner(Corners::FortyFive), [p(8, 2), p(4, -1)]);
        assert_eq!(corner(Corners::Ninety), [p(11, 2), p(1, -1)]);
        assert_eq!(corner(Corners::Free), [None, None]);
        for way in Corners::FortyFive.ways(a, b).into_iter().flatten() {
            assert!((way.length() - Corners::FortyFive.distance(a, b)).abs() < 1e-9);
        }
        assert!(Corners::Rounded.ways(a, Point::new(6, 7))[1].is_none());
    }
}

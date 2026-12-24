//! Which way a leg goes, and how sharply two legs meet.

use ecad_model::{Nm, Point};

/// A direction in tenths of a degree, from +x towards +y.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Heading(i16);

const WHOLE: i16 = 3600;

impl Heading {
    /// The way from `a` to `b`, which must not be the same place.
    pub fn of(a: Point, b: Point) -> Self {
        let d = b - a;
        let eighth = |n: i16| Self(n * 450);
        if d.x == 0 {
            eighth(if d.y > 0 { 2 } else { 6 })
        } else if d.y == 0 {
            eighth(if d.x > 0 { 0 } else { 4 })
        } else if d.x.abs() == d.y.abs() {
            eighth(match (d.x > 0, d.y > 0) {
                (true, true) => 1,
                (false, true) => 3,
                (false, false) => 5,
                (true, false) => 7,
            })
        } else {
            let tenths = (d.y as f64).atan2(d.x as f64).to_degrees() * 10.0;
            Self((tenths.round() as i16).rem_euclid(WHOLE))
        }
    }

    /// How far a track has to turn to go on in the other direction, from 0 to 180 degrees.
    pub fn turn(self, onto: Self) -> f64 {
        let apart = (self.0 - onto.0).rem_euclid(WHOLE);
        f64::from(apart.min(WHOLE - apart)) / 10.0
    }

    /// Whether it is one of the four slanted ones of a 45 degree grid.
    pub fn is_diagonal(self) -> bool {
        self.0 % 900 == 450
    }

    /// Whether it goes sideways.
    pub fn is_level(self) -> bool {
        self.0 % 1800 == 0
    }

    /// The direction of something turned by so many degrees, anticlockwise on screen.
    pub fn of_angle(degrees: f64) -> Self {
        Self(((-degrees * 10.0).round() as i64).rem_euclid(i64::from(WHOLE)) as i16)
    }

    /// The step of `length` in this direction, for one of the eight directions of a 45 degree grid.
    pub fn step(self, length: Nm) -> Point {
        let (x, y) = match self.0 / 450 {
            0 => (1, 0),
            1 => (1, 1),
            2 => (0, 1),
            3 => (-1, 1),
            4 => (-1, 0),
            5 => (-1, -1),
            6 => (0, -1),
            _ => (1, -1),
        };
        Point::new(x * length, y * length)
    }
}

/// The direction to the left of the leg from `a` to `b`, as a step of about one nanometre in each axis
/// that a leg can be moved along without losing its direction.
pub(crate) fn square_to(a: Point, b: Point) -> (f64, f64) {
    let d = b - a;
    let length = a.distance(b).max(1.0);
    (-d.y as f64 / length, d.x as f64 / length)
}

/// The direction from `a` to `b` as a step in each axis. In the eight directions of 45 degrees the steps are whole,
/// so that going any number of them is exact.
pub(crate) fn unit(a: Point, b: Point) -> (f64, f64) {
    let d = b - a;
    let is_even = d.x == 0 || d.y == 0 || d.x.abs() == d.y.abs();
    let length = if is_even {
        d.x.abs().max(d.y.abs()) as f64
    } else {
        a.distance(b)
    };
    (d.x as f64 / length.max(1.0), d.y as f64 / length.max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_are_the_shorter_way_round() {
        let to = |x, y| Heading::of(Point::ZERO, Point::new(x, y));
        assert_eq!(to(5, 0).turn(to(5, 5)), 45.0);
        assert_eq!(to(5, 0).turn(to(5, -5)), 45.0);
        assert_eq!(to(0, -7).turn(to(0, 9)), 180.0);
        assert_eq!(to(-3, 3).turn(to(-3, -3)), 90.0);
        assert!((to(1000, 1).turn(to(1000, 0)) - 0.1).abs() < 0.05);
    }

    #[test]
    fn steps_go_the_way_of_their_heading() {
        for (x, y) in [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)] {
            let way = Heading::of(Point::ZERO, Point::new(x * 9, y * 9));
            assert_eq!(way.step(9), Point::new(x * 9, y * 9));
            assert_eq!(way.is_diagonal(), x != 0 && y != 0);
        }
    }
}

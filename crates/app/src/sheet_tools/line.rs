//! A wire or a bus while it is being drawn: its corners so far, and the way to the pointer.

use ecad_edit::{
    outline::{Bend, way},
    schematic::elbow,
};
use ecad_model::{Point, WireKind};

/// What has been clicked so far.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub kind: WireKind,
    /// Every corner, from the start on.
    path: Vec<Point>,
    /// How many of them there were before each click.
    clicks: Vec<usize>,
    bend: Bend,
    /// Which way the piece to the pointer sets off, once somebody has chosen: level first at 90°, slanted first at 45°.
    side: Option<bool>,
}

impl Line {
    pub(super) fn new(kind: WireKind, at: Point, bend: Bend) -> Self {
        Self {
            kind,
            path: vec![at],
            clicks: vec![],
            bend,
            side: None,
        }
    }

    pub(super) fn last(&self) -> Point {
        self.path[self.path.len() - 1]
    }

    /// Every corner of it if it went on to a place.
    pub(super) fn to(&self, at: Point) -> Vec<Point> {
        let mut path = self.path.clone();
        if at != self.last() {
            path.extend(&self.way(at)[1..]);
        }
        path
    }

    /// What there is without the piece to the pointer. `None` when that is only where it began.
    pub(super) fn so_far(&self) -> Option<Vec<Point>> {
        (self.path.len() > 1).then(|| self.path.clone())
    }

    /// Goes on from a place.
    pub(super) fn add(&mut self, at: Point) {
        self.clicks.push(self.path.len());
        self.path = self.to(at);
        self.side = None;
    }

    /// Takes back the last click. False when there is only the start.
    pub(super) fn take_back(&mut self) -> bool {
        let last = self.clicks.pop();
        if let Some(before) = last {
            self.path.truncate(before);
        }
        last.is_some()
    }

    /// Puts the corner on the way to a place on the other side.
    pub(super) fn turn(&mut self, at: Point) {
        self.side = Some(match self.bend {
            Bend::Ninety => self.way(at)[1].y != self.last().y,
            _ => self.side != Some(true),
        });
    }

    /// Bends in another way from the last corner on.
    pub(super) fn bend(&mut self, bend: Bend) {
        (self.bend, self.side) = (bend, None);
    }

    fn way(&self, at: Point) -> Vec<Point> {
        match self.bend {
            Bend::Ninety => elbow(self.last(), at, self.side),
            bend => way(self.last(), at, bend, self.side == Some(true)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn p(x: i64, y: i64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn clicks_add_corners_and_can_be_taken_back() {
        let mut line = Line::new(WireKind::Wire, p(0, 0), Bend::Ninety);
        assert_eq!(line.so_far(), None);
        assert_eq!(line.to(p(30, 10)), [p(0, 0), p(30, 0), p(30, 10)]);
        line.turn(p(30, 10));
        assert_eq!(line.to(p(30, 10)), [p(0, 0), p(0, 10), p(30, 10)]);
        line.add(p(30, 10));
        line.add(p(50, 10));
        assert_eq!(line.so_far().unwrap(), [p(0, 0), p(0, 10), p(30, 10), p(50, 10)]);
        assert_eq!(
            line.to(p(50, 10)),
            line.so_far().unwrap(),
            "nothing is added where it is already"
        );
        assert!(line.take_back());
        assert_eq!(line.last(), p(30, 10));
        assert!(line.take_back());
        assert_eq!((line.last(), line.so_far()), (p(0, 0), None));
        assert!(!line.take_back());
    }

    #[test]
    fn a_line_bends_as_it_is_told_from_the_last_corner_on() {
        let mut line = Line::new(WireKind::Wire, p(0, 0), Bend::FortyFive);
        assert_eq!(line.to(p(30, 10)), [p(0, 0), p(20, 0), p(30, 10)]);
        line.turn(p(30, 10));
        assert_eq!(line.to(p(30, 10)), [p(0, 0), p(10, 10), p(30, 10)]);
        line.turn(p(30, 10));
        line.add(p(30, 10));
        line.bend(Bend::Free);
        assert_eq!(line.to(p(37, 30)), [p(0, 0), p(20, 0), p(30, 10), p(37, 30)]);
    }
}

//! An outline while it is being clicked: its pieces so far, the way to the pointer, and what it becomes when closed.

use ecad_model::{Arc3, Point};

use super::bend::{Bend, arc, arc_end_way, corners};
use super::crossing::crosses_itself;

/// One piece of an outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    Line(Point, Point),
    Arc(Arc3),
}

impl Leg {
    /// Where it ends.
    pub fn end(&self) -> Point {
        match self {
            Self::Line(_, end) => *end,
            Self::Arc(arc) => arc.end,
        }
    }

    /// Straight pieces along it, close enough to draw.
    pub fn pieces(&self) -> Vec<(Point, Point)> {
        match self {
            Self::Line(a, b) => vec![(*a, *b)],
            Self::Arc(arc) => {
                let points = arc.flatten(ecad_model::MM / 200);
                points.windows(2).map(|pair| (pair[0], pair[1])).collect()
            }
        }
    }

    /// Which way it goes on at its end.
    fn end_way(&self) -> Option<[f64; 2]> {
        match self {
            Self::Line(a, b) => Some([(b.x - a.x) as f64, (b.y - a.y) as f64]),
            Self::Arc(arc) => arc_end_way(arc),
        }
    }
}

/// What has been clicked so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    start: Point,
    legs: Vec<Leg>,
    /// How many legs there were before each click.
    clicks: Vec<usize>,
    pub bend: Bend,
    /// Whether the corner on the way to the pointer is on the other side.
    pub turned: bool,
}

impl Drawing {
    /// Begins at the first click.
    pub fn new(start: Point, bend: Bend) -> Self {
        Self {
            start,
            legs: vec![],
            clicks: vec![],
            bend,
            turned: false,
        }
    }

    pub fn start(&self) -> Point {
        self.start
    }

    /// The last corner that was clicked.
    pub fn last(&self) -> Point {
        self.legs.last().map_or(self.start, Leg::end)
    }

    /// The pieces that are fixed.
    pub fn legs(&self) -> &[Leg] {
        &self.legs
    }

    /// The pieces from the last corner to a place.
    pub fn to(&self, at: Point) -> Vec<Leg> {
        let from = self.last();
        if at == from {
            return vec![];
        }
        let way = self.legs.last().and_then(Leg::end_way);
        if let (Bend::Arc, Some(way)) = (self.bend, way)
            && let Some(arc) = arc(from, way, at)
        {
            return vec![Leg::Arc(arc)];
        }
        let points = corners(from, at, self.bend, self.turned);
        points.windows(2).map(|pair| Leg::Line(pair[0], pair[1])).collect()
    }

    /// Goes on to a place.
    pub fn add(&mut self, at: Point) {
        let more = self.to(at);
        if !more.is_empty() {
            self.clicks.push(self.legs.len());
            self.legs.extend(more);
        }
        self.turned = false;
    }

    /// Takes back the last click. False when only the start is left.
    pub fn take_back(&mut self) -> bool {
        let last = self.clicks.pop();
        if let Some(before) = last {
            self.legs.truncate(before);
        }
        last.is_some()
    }

    /// Whether a click there closes it: it is at the start, and the outline would have room in it.
    pub fn closes_at(&self, at: Point) -> bool {
        at == self.start && self.legs.len() >= 2
    }

    /// The whole outline, closed by a straight line back to the start, or why it cannot be.
    pub fn closed(&self) -> Result<Vec<Leg>, &'static str> {
        let mut legs = self.legs.clone();
        if self.last() != self.start {
            legs.push(Leg::Line(self.last(), self.start));
        }
        let pieces: Vec<(Point, Point)> = legs.iter().flat_map(Leg::pieces).collect();
        if pieces.len() >= 3 && crosses_itself(&pieces) {
            return Err("The outline crosses itself.");
        }
        if pieces.len() < 3 || area(&pieces).abs() < 1.0 {
            return Err("An outline needs room inside it. Click at least three corners.");
        }
        Ok(legs)
    }

    /// The corners of the closed outline, for an area, which has no arcs.
    pub fn ring(&self) -> Result<Vec<Point>, &'static str> {
        let legs = self.closed()?;
        Ok(legs.iter().flat_map(Leg::pieces).map(|(a, _)| a).collect())
    }
}

/// Twice the area inside, by the shoelace formula.
fn area(pieces: &[(Point, Point)]) -> f64 {
    pieces
        .iter()
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn p(x: i64, y: i64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn clicks_add_corners_that_can_be_taken_back() {
        let mut drawing = Drawing::new(p(0, 0), Bend::Ninety);
        drawing.add(p(10, 4));
        assert_eq!(
            drawing.legs(),
            [Leg::Line(p(0, 0), p(10, 0)), Leg::Line(p(10, 0), p(10, 4))]
        );
        drawing.add(p(10, 4));
        assert_eq!(drawing.legs().len(), 2, "a click where it is adds nothing");
        drawing.add(p(0, 4));
        assert!(drawing.take_back());
        assert_eq!(drawing.last(), p(10, 4));
        assert!(drawing.take_back());
        assert_eq!(drawing.last(), p(0, 0));
        assert!(!drawing.take_back());
    }

    #[test]
    fn it_closes_at_the_start_once_there_is_room() {
        let mut drawing = Drawing::new(p(0, 0), Bend::Free);
        drawing.add(p(10, 0));
        assert!(!drawing.closes_at(p(0, 0)));
        assert!(drawing.closed().is_err(), "a line has no room in it");
        drawing.add(p(10, 10));
        assert!(drawing.closes_at(p(0, 0)));
        assert_eq!(drawing.ring().unwrap(), [p(0, 0), p(10, 0), p(10, 10)]);
    }

    #[test]
    fn an_outline_that_crosses_itself_is_refused() {
        let mut drawing = Drawing::new(p(0, 0), Bend::Free);
        for at in [p(10, 0), p(0, 10), p(10, 10)] {
            drawing.add(at);
        }
        assert_eq!(drawing.closed(), Err("The outline crosses itself."));
    }

    #[test]
    fn an_arc_goes_on_from_the_last_piece() {
        let mut drawing = Drawing::new(p(0, 0), Bend::Arc);
        drawing.add(p(1000, 0));
        assert!(
            matches!(drawing.legs(), [Leg::Line(..)]),
            "the first piece has nothing to go on from"
        );
        drawing.add(p(1000, 2000));
        let Leg::Arc(arc) = drawing.legs()[1] else {
            panic!("an arc")
        };
        assert_eq!(arc.mid, p(2000, 1000));
        assert!(drawing.closed().is_ok());
    }
}

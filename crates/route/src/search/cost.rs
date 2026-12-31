//! What makes one way better than another.

use ecad_model::Nm;

use crate::shape::{Corners, Heading, Way};

/// Which way a route starts where two are equally short.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Posture {
    /// Along an axis first, or sideways first where all legs are along an axis.
    #[default]
    Straight,
    Slanted,
}

impl Posture {
    pub fn other(self) -> Self {
        match self {
            Self::Straight => Self::Slanted,
            Self::Slanted => Self::Straight,
        }
    }
}

/// The long axis of a pad that a way starts or ends on. Tracks leave such pads along it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PadEnd {
    pub axis: Heading,
    /// Whether it is as good to leave it square to that, as with a pad that is as wide as long.
    pub is_square: bool,
    /// From its middle to its edge, along that axis and square to it.
    pub half: (Nm, Nm),
}

impl PadEnd {
    /// How far it is from the middle to the edge in this direction. `None` when that is not straight out.
    pub fn reach(self, heading: Heading) -> Option<Nm> {
        let turn = self.axis.turn(heading);
        match turn.min(180.0 - turn) {
            off if off < 1.0 => Some(self.half.0),
            off if off > 89.0 && self.is_square => Some(self.half.1),
            _ => None,
        }
    }

    /// In turns.
    fn cost(self, heading: Heading) -> f64 {
        let turn = self.axis.turn(heading);
        let off = turn.min(180.0 - turn);
        match off {
            _ if off < 1.0 => 0.0,
            _ if off < 89.0 => crate::zz("slant", 1.3),
            _ if self.is_square => 0.0,
            _ => crate::zz("side", 0.6),
        }
    }
}

/// How ways are compared: by their length, with something added for each turn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cost {
    pub corners: Corners,
    /// The length that a plain turn is worth.
    pub turn: f64,
    pub posture: Posture,
    /// What the other posture costs, in turns.
    pub other_posture: f64,
    pub start: Option<PadEnd>,
    pub end: Option<PadEnd>,
    /// The direction of a track that goes on from the end.
    pub leads_on: Option<Heading>,
}

impl Cost {
    /// `width` and `clearance` are those of the track: a turn is worth about as much as moving over by one
    /// track and back.
    pub fn new(corners: Corners, width: Nm, clearance: Nm) -> Self {
        Self {
            corners,
            turn: 2.0 * (width + clearance).max(1) as f64,
            posture: Posture::Straight,
            other_posture: 0.0,
            start: None,
            end: None,
            leads_on: None,
        }
    }

    /// Of a turn from one direction to another.
    pub fn turning(&self, from: Option<Heading>, to: Heading) -> f64 {
        from.map_or(0.0, |from| self.corners.turn_cost(from.turn(to)) * self.turn)
    }

    /// Of a route with corners that starts in this direction.
    pub fn of_posture(&self, first: Heading) -> f64 {
        let is_wanted = match (self.corners, self.posture) {
            (Corners::Free, _) => true,
            (Corners::Ninety, Posture::Straight) => first.is_level(),
            (Corners::Ninety, Posture::Slanted) => !first.is_level(),
            (_, posture) => first.is_diagonal() == (posture == Posture::Slanted),
        };
        if is_wanted { 0.0 } else { self.other_posture * self.turn }
    }

    /// Of a way when coming from `before`. `at_start` and `at_end` say whether it touches the ends of the
    /// whole route.
    pub fn of(&self, way: Way, before: Option<Heading>, at_start: bool, at_end: bool) -> f64 {
        let Some((first, last)) = way.headings() else {
            return 0.0;
        };
        let mut cost = way.length() + self.turning(before, first) + self.turning(Some(first), last);
        if at_start {
            cost += self.start.map_or(0.0, |pad| pad.cost(first)) * self.turn;
            cost += way.corner.map_or(0.0, |_| self.of_posture(first));
        }
        if at_end {
            cost += self.end.map_or(0.0, |pad| pad.cost(last)) * self.turn;
            cost += self.leads_on.map_or(0.0, |on| self.turning(Some(last), on));
        }
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::Point;

    #[test]
    fn a_long_pad_is_left_along_its_axis() {
        let pad = PadEnd {
            axis: Heading::of_angle(90.0),
            is_square: false,
            half: (2, 1),
        };
        let to = |x, y| pad.cost(Heading::of(Point::ZERO, Point::new(x, y)));
        assert_eq!((to(0, 5), to(0, -5)), (0.0, 0.0));
        assert!(to(5, 0) > 0.0 && to(5, 5) > to(5, 0));
    }

    #[test]
    fn of_two_equal_ways_the_posture_decides() {
        let mut cost = Cost::new(Corners::FortyFive, 100, 100);
        cost.other_posture = 0.9;
        let [straight, slanted] = Corners::FortyFive.ways(Point::ZERO, Point::new(500, 100));
        let of = |cost: &Cost, way: Option<Way>| cost.of(way.unwrap(), None, true, true);
        assert!(of(&cost, straight) < of(&cost, slanted));
        cost.posture = Posture::Slanted;
        assert!(of(&cost, straight) > of(&cost, slanted));
    }
}

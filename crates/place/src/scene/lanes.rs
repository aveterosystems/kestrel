//! The way of a differential pair, which other parts leave free. It can't go round things as easily as one track can, and
//! each change of layer costs it two vias in both halves and a gap in the ground beneath (Texas Instruments SPRAAR7,
//! *High-Speed Interface Layout Guidelines*, 3.3: few bends, few vias, no stubs).

use ecad_model::{Nm, Point, Rect};

use super::wires::PinAt;
use super::{Scene, Spot, moved, overlap};

/// Half of what a pair takes from the courtyards beside it: 0.2 mm wide with a gap of 0.25 mm and a clearance of 0.2 mm,
/// less the 0.15 mm or more that a courtyard has round its pads.
const HALF: Nm = 400_000;
/// It leaves both of its ends square to them for so long.
const STRAIGHT: Nm = 1_000_000;
/// With more than this in its way it goes under all of that at once, and it's no worse for more.
const UNDER: f64 = 5.0e6;
/// Where its other end isn't among the bodies it is free for so long.
const OUT: Nm = 4_000_000;

pub(crate) struct Lane {
    /// The two pins of the chip and of what it leads to.
    pub from: [PinAt; 2],
    pub to: Option<[PinAt; 2]>,
    /// The bodies that may be in its way, and its ends.
    pub bodies: Vec<u32>,
}

impl Lane {
    /// How much of it is under other bodies, in nanometres, up to `UNDER`: of the two ways with one turn of 45 degrees, the
    /// freer one.
    pub fn blocked(&self, scene: &Scene, spots: &[Spot]) -> f64 {
        let (a, out_a) = end(scene, spots, self.from);
        let far = |by: Nm| Point::new(a.x + out_a.x * by, a.y + out_a.y * by);
        let ways: Vec<Vec<Point>> = match self.to {
            None => vec![vec![a, far(OUT)]],
            Some(to) => {
                let (b, out_b) = end(scene, spots, to);
                let (start, stop) = (
                    far(STRAIGHT),
                    Point::new(b.x + out_b.x * STRAIGHT, b.y + out_b.y * STRAIGHT),
                );
                let corners = corners(start, stop);
                corners.map(|corner| vec![a, start, corner, stop, b]).to_vec()
            }
        };
        let side = scene.bodies[self.from[0].0 as usize].pins[self.from[0].1 as usize].side;
        let side = usize::from(side.unwrap_or(0));
        let around = Rect::around(ways.iter().flatten().copied()).grown(HALF);
        let near = self.bodies.iter().map(|&body| (body as usize, spots[body as usize]));
        // This is asked for each move of any body, and most are nowhere near.
        let is_near = |&(body, spot): &(usize, Spot)| {
            let whole = &scene.pose(body, spot).whole[side];
            !whole.is_empty() && overlap(&moved(whole, spot.at), &around)
        };
        let near = near.filter(is_near);
        let boxes = near.flat_map(|(body, spot)| {
            scene.pose(body, spot).boxes[side]
                .iter()
                .map(move |r| moved(r, spot.at))
        });
        let boxes: Vec<Rect> = boxes.collect();
        let under = |way: &Vec<Point>| -> f64 {
            // What its ends are on is not in its way, nor what stands beside it at the connector.
            let is_end = |r: &Rect| r.contains(a) || self.to.is_some() && way.last().is_some_and(|b| r.contains(*b));
            let boxes = boxes.iter().filter(|r| !is_end(r)).map(|r| r.grown(HALF));
            boxes
                .map(|r| way.windows(2).map(|leg| inside(leg[0], leg[1], &r)).sum::<f64>())
                .sum()
        };
        ways.iter().map(under).fold(UNDER, f64::min)
    }
}

/// Between two pins, and which way is out of their body there: along one axis, square to the line between them.
fn end(scene: &Scene, spots: &[Spot], pins: [PinAt; 2]) -> (Point, Point) {
    let [one, other] = pins.map(|pin| scene.pin(pin, spots));
    let at = Point::new((one.x + other.x) / 2, (one.y + other.y) / 2);
    let body = pins[0].0 as usize;
    let from = at - super::middle(&scene.around(body, spots[body]));
    let is_level = (one.y - other.y).abs() > (one.x - other.x).abs();
    let out = match is_level {
        true => Point::new(from.x.signum(), 0),
        false => Point::new(0, from.y.signum()),
    };
    (at, out)
}

/// Where a way from one place to another turns, if it starts straight or at 45 degrees.
fn corners(from: Point, to: Point) -> [Point; 2] {
    let by = to - from;
    let slant = by.x.abs().min(by.y.abs());
    let slant = Point::new(by.x.signum() * slant, by.y.signum() * slant);
    [to - slant, from + slant]
}

/// How long a line runs inside a box.
fn inside(from: Point, to: Point, r: &Rect) -> f64 {
    let (mut enters, mut leaves) = (0.0f64, 1.0f64);
    for (at, by, min, max) in [
        (from.x, to.x - from.x, r.min.x, r.max.x),
        (from.y, to.y - from.y, r.min.y, r.max.y),
    ] {
        if by == 0 {
            if at < min || at > max {
                return 0.0;
            }
            continue;
        }
        let (one, other) = ((min - at) as f64 / by as f64, (max - at) as f64 / by as f64);
        enters = enters.max(one.min(other));
        leaves = leaves.min(one.max(other));
    }
    (leaves - enters).max(0.0) * from.distance(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_inside_a_box_for_as_long_as_it_runs_through_it() {
        let r = Rect::around([Point::new(10, 10), Point::new(20, 30)]);
        let long = |a: (Nm, Nm), b: (Nm, Nm)| inside(Point::new(a.0, a.1), Point::new(b.0, b.1), &r).round();
        assert_eq!(long((0, 20), (100, 20)), 10.0);
        assert_eq!(long((0, 5), (100, 5)), 0.0);
        assert_eq!(long((12, 12), (15, 16)), 5.0);
        assert_eq!(long((0, 0), (40, 40)), 14.0);
        assert_eq!(long((0, 0), (5, 5)), 0.0);
    }

    #[test]
    fn a_way_turns_once_by_45_degrees() {
        let ways = corners(Point::ZERO, Point::new(-30, 10));
        assert_eq!(ways, [Point::new(-20, 0), Point::new(-10, 10)]);
    }
}

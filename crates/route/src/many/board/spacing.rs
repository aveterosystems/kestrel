//! How many places the middles of two things on the grid have to be apart.

use std::collections::HashMap;

use crate::many::board::grid::WAYS;

/// What moves between places: a track goes from one to the next, a via stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::many) enum Stays {
    Yes,
    No,
}

/// Places with fewer than this many squares of a step between them are too near: the square of the least distance
/// at which neither the places nor the way on from one of them to its neighbour comes nearer than asked.
pub(in crate::many) type Squares = i32;

/// Works it out once for each distance.
#[derive(Default)]
pub(in crate::many) struct Spacing(HashMap<(i64, Stays, Stays), Squares>);

/// Rounding of the grid is no reason to keep further apart.
const ROUNDING: f64 = 1.0;

impl Spacing {
    /// For two things whose middles have to be `apart` nanometres from each other.
    pub fn squares(&mut self, apart: i64, step: i64, a: Stays, b: Stays) -> Squares {
        *self.0.entry((apart, a, b)).or_insert_with(|| {
            let least = (apart as f64 - ROUNDING) / step as f64;
            find(least, a, b)
        })
    }
}

fn find(least: f64, a: Stays, b: Stays) -> Squares {
    let reach = least.max(0.0).ceil() as i32 + 3;
    let mut too_near = 0;
    for y in -reach..=reach {
        for x in -reach..=reach {
            for from in steps(a) {
                for by in steps(b) {
                    let other = ((x, y), (x + by.0, y + by.1));
                    if apart(((0, 0), from), other) < least {
                        too_near = too_near.max(nearest_ends(from, other));
                    }
                }
            }
        }
    }
    too_near + 1
}

/// The square of the distance between the two nearest places of two steps.
fn nearest_ends(from: (i32, i32), other: ((i32, i32), (i32, i32))) -> Squares {
    let square = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2);
    let ends = [(0, 0), from]
        .into_iter()
        .flat_map(|a| [other.0, other.1].map(|b| square(a, b)));
    ends.min().unwrap_or(0)
}

fn steps(stays: Stays) -> impl Iterator<Item = (i32, i32)> {
    let still = (stays == Stays::Yes).then_some((0, 0));
    let ways = WAYS.into_iter().filter(move |_| stays == Stays::No);
    still.into_iter().chain(ways)
}

type Leg = ((i32, i32), (i32, i32));

/// The distance between two steps, in steps.
fn apart(a: Leg, b: Leg) -> f64 {
    if cross(a, b) {
        return 0.0;
    }
    let ends = [to_leg(a.0, b), to_leg(a.1, b), to_leg(b.0, a), to_leg(b.1, a)];
    ends.into_iter().fold(f64::MAX, f64::min)
}

fn cross(a: Leg, b: Leg) -> bool {
    let side = |leg: Leg, p: (i32, i32)| (leg.1.0 - leg.0.0) * (p.1 - leg.0.1) - (leg.1.1 - leg.0.1) * (p.0 - leg.0.0);
    side(a, b.0) * side(a, b.1) < 0 && side(b, a.0) * side(b, a.1) < 0
}

fn to_leg(p: (i32, i32), leg: Leg) -> f64 {
    let (dx, dy) = (f64::from(leg.1.0 - leg.0.0), f64::from(leg.1.1 - leg.0.1));
    let (px, py) = (f64::from(p.0 - leg.0.0), f64::from(p.1 - leg.0.1));
    let along = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
    (px - along * dx).hypot(py - along * dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: i64 = 50_000;

    #[test]
    fn vias_need_just_the_distance() {
        let squares = Spacing::default().squares(500_000, STEP, Stays::Yes, Stays::Yes);
        // Ten places apart is enough, and 7 along with 7 down is the last that is not.
        assert!((99..=100).contains(&squares), "{squares}");
    }

    #[test]
    fn tracks_side_by_side_keep_the_distance_exactly() {
        // Eight places are 0.4 mm, which two tracks beside each other keep on the whole way. 6 along with 5 down is
        // the last that is not enough.
        let squares = Spacing::default().squares(400_000, STEP, Stays::No, Stays::No);
        assert!((62..=64).contains(&squares), "{squares}");
    }

    #[test]
    fn no_two_steps_from_places_far_enough_apart_come_nearer() {
        for tenths in [15, 32, 47, 81] {
            let least = f64::from(tenths) / 10.0;
            let squares = find(least, Stays::No, Stays::No);
            for y in -14..=14_i32 {
                for x in -14..=14_i32 {
                    for (a, b) in WAYS.iter().flat_map(|a| WAYS.map(|b| (*a, b))) {
                        let other = ((x, y), (x + b.0, y + b.1));
                        let is_far = nearest_ends(a, other) >= squares;
                        assert!(!is_far || apart(((0, 0), a), other) >= least, "{x} {y} {a:?} {b:?}");
                    }
                }
            }
        }
    }
}

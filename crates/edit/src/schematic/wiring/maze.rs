//! A way through a crowded place, for when every simple one would join something.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashSet};

use ecad_model::*;

use super::route::{Router, STEP};

/// How many steps around the two places are looked at.
const AROUND: Nm = 12;
/// Places farther apart than this many steps are not worth the time while something is dragged.
const FARTHEST: usize = 200;
/// What a corner and a step across a part cost, in steps.
const CORNER: u32 = 4;
const OVER_PART: u32 = 20;

/// Lines that a wire may lie on. A place is one of each, and the way it was come to: 0 level, 1 upright.
struct Maze {
    xs: Vec<Nm>,
    ys: Vec<Nm>,
}

type Place = (usize, usize, usize);

/// The shortest way with few corners that joins only what `own` holds. The first and the last place may have
/// anything.
pub(super) fn search(router: &Router, a: Point, b: Point, own: &HashSet<u32>) -> Option<Vec<Point>> {
    let maze = Maze {
        xs: lines(a.x, b.x)?,
        ys: lines(a.y, b.y)?,
    };
    let start = (maze.xs.binary_search(&a.x).ok()?, maze.ys.binary_search(&a.y).ok()?);
    let end = (maze.xs.binary_search(&b.x).ok()?, maze.ys.binary_search(&b.y).ok()?);
    // No way is shorter than this, so what leads away from the end is looked at last.
    let left = |(x, y, _): Place| (x.abs_diff(end.0) + y.abs_diff(end.1)) as u32;
    let over_part = maze.steps_over(router.bodies());
    let foreign = router.wiring.contacts.places().filter(|p| *p != a && *p != b);
    let joining = maze.steps_onto(foreign.filter(|p| router.is_foreign(*p, own)));
    let number = |(x, y, way): Place| (y * maze.xs.len() + x) * 2 + way;
    let mut costs = vec![u32::MAX; maze.xs.len() * maze.ys.len() * 2];
    let mut from: Vec<Option<Place>> = vec![None; costs.len()];
    let mut done = vec![false; costs.len()];
    let mut open = BinaryHeap::new();
    for way in [0, 1] {
        costs[number((start.0, start.1, way))] = 0;
        open.push(Reverse((left((start.0, start.1, way)), (start.0, start.1, way))));
    }
    while let Some(Reverse((_, place))) = open.pop() {
        let here = maze.point(place);
        if here == b {
            return Some(maze.way_to(place, |p| from[number(p)]));
        }
        if done[number(place)] {
            continue;
        }
        done[number(place)] = true;
        let cost = costs[number(place)];
        let can_turn = here == a || !router.is_bad_corner(here, own);
        for next in maze.beside(place) {
            if done[number(next)] {
                continue;
            }
            let turns = next.2 != place.2;
            if turns && !can_turn {
                continue;
            }
            let step = number((place.0.min(next.0), place.1.min(next.1), next.2));
            if joining[step] {
                continue;
            }
            let over = if over_part[step] { OVER_PART } else { 0 };
            let cost = cost + 1 + over + if turns { CORNER } else { 0 };
            if cost < costs[number(next)] {
                costs[number(next)] = cost;
                from[number(next)] = Some(place);
                open.push(Reverse((cost + left(next), next)));
            }
        }
    }
    None
}

/// Lines a step apart around two places, and on both.
fn lines(a: Nm, b: Nm) -> Option<Vec<Nm>> {
    let (low, high) = (a.min(b) - AROUND * STEP, a.max(b) + AROUND * STEP);
    let first = a - (a - low) / STEP * STEP;
    let count = ((high - first) / STEP) as usize;
    let lines = (0..=count as Nm).map(|n| first + n * STEP).chain([b]);
    (count <= FARTHEST).then(|| lines.collect::<BTreeSet<_>>().into_iter().collect())
}

impl Maze {
    fn point(&self, (x, y, _): Place) -> Point {
        Point::new(self.xs[x], self.ys[y])
    }

    /// The steps to the right of each place and down from it that have one of some places on them or at an end.
    fn steps_onto(&self, places: impl Iterator<Item = Point>) -> Vec<bool> {
        let mut onto = vec![false; self.xs.len() * self.ys.len() * 2];
        // The steps between lines that have a place on them, two of them when it is on a line.
        let steps = |all: &[Nm], v: Nm| {
            let (first, last) = (all.partition_point(|&l| l < v), all.partition_point(|&l| l <= v));
            first.saturating_sub(1)..last.min(all.len() - 1)
        };
        for p in places {
            if let Ok(y) = self.ys.binary_search(&p.y) {
                steps(&self.xs, p.x).for_each(|x| onto[(y * self.xs.len() + x) * 2] = true);
            }
            if let Ok(x) = self.xs.binary_search(&p.x) {
                steps(&self.ys, p.y).for_each(|y| onto[(y * self.xs.len() + x) * 2 + 1] = true);
            }
        }
        onto
    }

    /// The same for steps that run over a part.
    fn steps_over(&self, bodies: &[Rect]) -> Vec<bool> {
        let mut over = vec![false; self.xs.len() * self.ys.len() * 2];
        // The lines inside a box, and the steps that reach into it.
        let lines =
            |all: &[Nm], low: Nm, high: Nm| (all.partition_point(|&v| v <= low), all.partition_point(|&v| v < high));
        for body in bodies {
            let (left, right) = lines(&self.xs, body.min.x, body.max.x);
            let (top, bottom) = lines(&self.ys, body.min.y, body.max.y);
            for y in top.saturating_sub(1)..bottom {
                for x in left.saturating_sub(1)..right {
                    let place = (y * self.xs.len() + x) * 2;
                    over[place] |= y >= top;
                    over[place + 1] |= x >= left;
                }
            }
        }
        over
    }

    fn beside(&self, (x, y, _): Place) -> impl Iterator<Item = Place> {
        let level = [x.checked_sub(1), Some(x + 1).filter(|&x| x < self.xs.len())];
        let upright = [y.checked_sub(1), Some(y + 1).filter(|&y| y < self.ys.len())];
        let level = level.into_iter().flatten().map(move |x| (x, y, 0));
        level.chain(upright.into_iter().flatten().map(move |y| (x, y, 1)))
    }

    /// The corners on the way to a place, with both of its ends.
    fn way_to(&self, last: Place, from: impl Fn(Place) -> Option<Place>) -> Vec<Point> {
        let places: Vec<Place> = std::iter::successors(Some(last), |&p| from(p)).collect();
        let mut way = vec![self.point(last)];
        way.extend(places.windows(2).filter(|p| p[0].2 != p[1].2).map(|p| self.point(p[1])));
        way.extend(places.last().map(|&first| self.point(first)));
        way.reverse();
        way.dedup();
        way
    }
}

//! Takes out small steps to the side: two legs go on until they meet, and what lay between them goes. At an end, a leg
//! moves sideways as a whole until it starts there, such as in the middle of a pad. Tightening alone doesn't find that,
//! as it only goes from one corner that is there to another.

use ecad_model::{Nm, Point};

use crate::room::Room;
use crate::search::Cost;
use crate::shape::{Heading, Path};
use crate::tidy::price;

/// So many legs may go at once.
const MOST_LEGS: usize = 4;
/// Every time leaves the path better than it was.
const MOST_TIMES: usize = 100;

pub(super) fn without_jogs(room: &mut Room, path: Path, before: Option<Heading>, cost: &Cost) -> Path {
    let mut path = path;
    for _ in 0..MOST_TIMES {
        let worth = |path: &Path| price(path.points(), before, cost, true, true);
        let own = worth(&path);
        let mut best: Option<(f64, Path)> = None;
        for new in shorter(path.points()) {
            let costs = worth(&new);
            // A saving of less than a micrometre is only rounding.
            let is_better = costs < best.as_ref().map_or(own - 1000.0, |(least, _)| *least);
            // The corner may be none, and then the legs on both sides of it are one.
            let is_new = |leg: &(Point, Point)| !path.legs().any(|old| old == *leg);
            if is_better && new.legs().filter(is_new).all(|(a, b)| room.is_clear(a, b)) {
                best = Some((costs, new));
            }
        }
        let Some((_, new)) = best else { break };
        path = new;
    }
    path
}

/// The path with some legs left out, for all that can be.
fn shorter(points: &[Point]) -> Vec<Path> {
    let legs = points.len().saturating_sub(1);
    let mut all = Vec::new();
    for first in 0..legs {
        for last in first + 2..legs.min(first + MOST_LEGS + 2) {
            let Some(corner) = meeting((points[first], points[first + 1]), (points[last], points[last + 1])) else {
                continue;
            };
            let kept = points[..=first].iter().chain([&corner]).chain(&points[last + 1..]);
            all.push(Path::through(kept.copied()));
        }
    }
    all.extend(onto_start(points));
    let back: Vec<Point> = points.iter().rev().copied().collect();
    let onto_end = onto_start(&back).into_iter();
    all.extend(onto_end.map(|path| Path::through(path.points().iter().rev().copied())));
    all
}

/// The path without its first leg or two, where the next one moves sideways to start where the path does.
fn onto_start(points: &[Point]) -> Vec<Path> {
    let start = points[0];
    let moved = (1..points.len().saturating_sub(2).min(3)).filter_map(|n| {
        let leg = (start, start + (points[n + 1] - points[n]));
        let corner = meeting(leg, (points[n + 1], points[n + 2]))?;
        let kept = [start, corner].into_iter().chain(points[n + 2..].iter().copied());
        Some(Path::through(kept))
    });
    moved.collect()
}

/// Where two legs meet when the first goes on for longer or shorter and the second starts earlier or later.
pub(super) fn meeting(first: (Point, Point), last: (Point, Point)) -> Option<Point> {
    let (d, e) = (first.1 - first.0, last.1 - last.0);
    let cross = |u: Point, v: Point| u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64;
    let steep = cross(d, e);
    if steep == 0.0 {
        return None;
    }
    let along = cross(last.0 - first.0, e) / steep;
    let at = first.0 + Point::new((d.x as f64 * along).round() as Nm, (d.y as f64 * along).round() as Nm);
    let goes_on = |from: Point, to: Point, leg: (Point, Point)| {
        from == to || Heading::of(from, to).turn(Heading::of(leg.0, leg.1)) < 0.2
    };
    (goes_on(first.0, at, first) && goes_on(at, last.1, last)).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legs_beside_a_jog_meet_where_their_lines_cross() {
        let p = |x, y| Point::new(x, y);
        // Level, down, level a little lower, and slanted: the level one goes on to the slant.
        let points = [p(0, 0), p(100, 0), p(110, 10), p(200, 10), p(300, 110)];
        let found = shorter(&points);
        assert!(found.iter().any(|path| path.points().contains(&p(190, 0))), "{found:?}");
        // From the other end the slant goes, and the level leg moves up to where the path starts.
        let back: Vec<Point> = points[1..].iter().rev().copied().collect();
        assert_eq!(onto_start(&back)[0].points(), [p(300, 110), p(210, 110), p(100, 0)]);
        // The slant can't start before the first leg does.
        assert_eq!(meeting((p(0, 0), p(100, 0)), (p(20, 50), p(20, 100))), Some(p(20, 0)));
        assert_eq!(meeting((p(0, 0), p(100, 0)), (p(-20, 50), p(-20, 100))), None);
    }
}

//! Taking a line round a ring, one way or the other, while its ends stay where they are.
//!
//! Ported from `LINE::Walkaround` in KiCad's `pcbnew/router/pns_line.cpp`.
//! Copyright (C) 2013-2014 CERN, Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Point;

use crate::shape::Path;

/// The path with the part between where it first goes into the ring and where it last comes out of it replaced by
/// the ring itself, the way the corners of the ring are in order or against it. The path as it is when it does
/// not go in, and `None` when one of its ends is inside.
pub(super) fn walk(path: &Path, ring: &[Point], forwards: bool) -> Option<Path> {
    let points = path.points();
    if ring.len() < 3 || points.len() < 2 {
        return Some(path.clone());
    }
    if is_inside(ring, points[0]) || is_inside(ring, points[points.len() - 1]) {
        return None;
    }
    let crossings = crossings(points, ring);
    let (Some(first), Some(last)) = (crossings.first(), crossings.last()) else {
        return Some(path.clone());
    };
    if (first.leg, first.along) == (last.leg, last.along) {
        // It only touches the ring.
        return Some(path.clone());
    }
    let mut new: Vec<Point> = points[..=first.leg].to_vec();
    new.push(first.at);
    new.extend(round(ring, first, last, forwards));
    new.push(last.at);
    new.extend_from_slice(&points[last.leg + 1..]);
    Some(Path::through(new).without_loops())
}

/// Whether a place is inside a convex ring and not on it.
pub(super) fn is_inside(ring: &[Point], p: Point) -> bool {
    let sides = ring.iter().zip(ring.iter().cycle().skip(1));
    let turns = sides.map(|(&a, &b)| cross(b - a, p - a).signum());
    let mut signs = turns.collect::<Vec<_>>();
    signs.dedup();
    matches!(signs[..], [one] if one != 0)
}

/// Where a leg of the path crosses a side of the ring.
#[derive(Clone, Copy, Debug)]
struct Crossing {
    leg: usize,
    /// How far along the leg, from 0 to 1.
    along: f64,
    side: usize,
    /// How far along the side.
    on_side: f64,
    at: Point,
}

/// Every crossing, in the order the path meets them.
fn crossings(points: &[Point], ring: &[Point]) -> Vec<Crossing> {
    let mut all = Vec::new();
    for (leg, pair) in points.windows(2).enumerate() {
        for side in 0..ring.len() {
            let (c, d) = (ring[side], ring[(side + 1) % ring.len()]);
            if let Some((along, on_side)) = meeting(pair[0], pair[1], c, d) {
                let at = pair[0] + scaled(pair[1] - pair[0], along);
                all.push(Crossing {
                    leg,
                    along,
                    side,
                    on_side,
                    at,
                });
            }
        }
    }
    all.sort_by(|a, b| {
        (a.leg, a.along)
            .partial_cmp(&(b.leg, b.along))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    all
}

/// The corners of the ring passed between two crossings.
fn round(ring: &[Point], first: &Crossing, last: &Crossing, forwards: bool) -> Vec<Point> {
    let n = ring.len();
    // On one side, the short way is along it, and the other is all the way round.
    let count = match (first.side == last.side, forwards) {
        (true, true) => usize::from(last.on_side < first.on_side) * n,
        (true, false) => usize::from(last.on_side > first.on_side) * n,
        (false, true) => (last.side + n - first.side) % n,
        (false, false) => (first.side + n - last.side) % n,
    };
    let corner = |k: usize| match forwards {
        true => ring[(first.side + 1 + k) % n],
        false => ring[(first.side + n - k) % n],
    };
    (0..count).map(corner).collect()
}

/// Where the leg from `a` to `b` crosses the one from `c` to `d`, as shares of the way along each.
fn meeting(a: Point, b: Point, c: Point, d: Point) -> Option<(f64, f64)> {
    let (r, s, q) = (b - a, d - c, c - a);
    let across = cross(r, s) as f64;
    if across == 0.0 {
        return None;
    }
    let t = cross(q, s) as f64 / across;
    let u = cross(q, r) as f64 / across;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

fn cross(a: Point, b: Point) -> i128 {
    a.x as i128 * b.y as i128 - a.y as i128 * b.x as i128
}

fn scaled(d: Point, share: f64) -> Point {
    Point::new((d.x as f64 * share).round() as i64, (d.y as f64 * share).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i64, y: i64) -> Point {
        Point::new(x, y)
    }

    /// A square from (-10, -10) to (10, 10).
    fn square() -> Vec<Point> {
        vec![p(-10, -10), p(10, -10), p(10, 10), p(-10, 10)]
    }

    #[test]
    fn a_line_through_a_ring_goes_round_it_either_way() {
        let line = Path::through([p(-30, 0), p(30, 0)]);
        let one = walk(&line, &square(), true).unwrap();
        let other = walk(&line, &square(), false).unwrap();
        let mut sides = [one.points().to_vec(), other.points().to_vec()];
        sides.sort();
        assert_eq!(
            sides[0],
            [p(-30, 0), p(-10, 0), p(-10, -10), p(10, -10), p(10, 0), p(30, 0)]
        );
        assert_eq!(
            sides[1],
            [p(-30, 0), p(-10, 0), p(-10, 10), p(10, 10), p(10, 0), p(30, 0)]
        );
    }

    #[test]
    fn a_line_that_misses_the_ring_stays() {
        let line = Path::through([p(-30, 20), p(30, 20)]);
        assert_eq!(walk(&line, &square(), true), Some(line));
    }

    #[test]
    fn an_end_inside_cannot_be_walked_round() {
        let line = Path::through([p(0, 0), p(30, 0)]);
        assert_eq!(walk(&line, &square(), true), None);
        assert!(is_inside(&square(), p(9, -9)) && !is_inside(&square(), p(10, 0)));
    }

    #[test]
    fn a_line_with_corners_inside_loses_them() {
        let line = Path::through([p(-30, 0), p(0, 5), p(30, 0)]);
        let walked = walk(&line, &square(), true).unwrap();
        assert!(!walked.points().iter().any(|&q| is_inside(&square(), q)), "{walked:?}");
    }
}

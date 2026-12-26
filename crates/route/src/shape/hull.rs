//! The places to turn at when going round something.

use ecad_model::{Nm, Point};

use super::Corners;

/// A place that has to be kept clear, and by how much.
pub(crate) type Round = (Point, f64);

/// The ring round places that legs can follow without coming closer than each of them asks, in order.
///
/// Its sides go in the directions that legs can go in, unless what it goes round is slanted otherwise.
pub(crate) fn around(places: &[Round], corners: Corners) -> Vec<Point> {
    let mut points: Vec<Point> = places.iter().flat_map(|&place| corners_of(place, corners)).collect();
    convex(&mut points)
}

fn corners_of((centre, radius): Round, corners: Corners) -> Vec<Point> {
    let far = radius.ceil() as Nm;
    let at = |x: Nm, y: Nm| centre + Point::new(x, y);
    if corners == Corners::Ninety {
        return vec![at(far, far), at(-far, far), at(-far, -far), at(far, -far)];
    }
    // The slanted sides are then as far from the middle as the others, or a little further.
    let near = (radius * (std::f64::consts::SQRT_2 - 1.0)).ceil() as Nm;
    let quarter = [(far, near), (near, far)];
    let signs = [(1, 1), (-1, 1), (-1, -1), (1, -1)];
    signs
        .iter()
        .flat_map(|(x, y)| quarter.map(|(a, b)| at(x * a, y * b)))
        .collect()
}

/// The corners of the smallest convex outline round all points.
pub(crate) fn convex(points: &mut Vec<Point>) -> Vec<Point> {
    points.sort_unstable();
    points.dedup();
    if points.len() < 3 {
        return points.clone();
    }
    let turns_left = |a: Point, b: Point, c: Point| {
        let (d, v) = (b - a, c - a);
        d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128 > 0
    };
    let half = |points: &mut dyn Iterator<Item = &Point>| {
        let mut side: Vec<Point> = Vec::new();
        for &p in points {
            while side.len() > 1 && !turns_left(side[side.len() - 2], side[side.len() - 1], p) {
                side.pop();
            }
            side.push(p);
        }
        side.pop();
        side
    };
    let mut ring = half(&mut points.iter());
    ring.extend(half(&mut points.iter().rev()));
    ring
}

/// The place on each side of a ring that is nearest to `p`.
pub(crate) fn nearest_on_ring(p: Point, ring: &[Point]) -> impl Iterator<Item = Point> {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(move |(&a, &b)| super::on_leg(p, a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_keeps_its_distance_on_all_sides() {
        for radius in [10.0, 300_000.0, 123_456.7] {
            let ring = around(&[(Point::new(5, 7), radius)], Corners::FortyFive);
            assert_eq!(ring.len(), 8);
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let d = *b - *a;
                assert!(d.x == 0 || d.y == 0 || d.x.abs() == d.y.abs());
                let v = *a - Point::new(5, 7);
                let apart = (d.x as f64 * v.y as f64 - d.y as f64 * v.x as f64).abs() / a.distance(*b);
                assert!(apart >= radius - 1e-3 && apart < radius + 2.0, "{apart} for {radius}");
            }
        }
    }

    #[test]
    fn a_ring_round_a_line_has_no_corner_it_does_not_need() {
        let line = [(Point::ZERO, 100.0), (Point::new(1000, 0), 100.0)];
        assert_eq!(around(&line, Corners::FortyFive).len(), 8);
        assert_eq!(around(&line, Corners::Ninety).len(), 4);
        let slanted = [(Point::ZERO, 100.0), (Point::new(1000, 1000), 100.0)];
        assert_eq!(around(&slanted, Corners::FortyFive).len(), 8);
    }
}

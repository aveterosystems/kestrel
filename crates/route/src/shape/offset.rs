//! A path moved sideways, as the two tracks of a pair are on either side of their middle line.

use ecad_model::Point;

/// The path moved `by` to the left of the way it goes, with each corner where the two moved legs meet, so that the
/// distance to the path is the same everywhere. Places that repeat count once.
pub(crate) fn offset(points: &[Point], by: f64) -> Vec<Point> {
    let mut points = points.to_vec();
    points.dedup();
    let lefts: Vec<(f64, f64)> = points.windows(2).map(|leg| left_of(leg[0], leg[1])).collect();
    let Some((&first, &last)) = lefts.first().zip(lefts.last()) else {
        return points;
    };
    points
        .iter()
        .enumerate()
        .map(|(n, &at)| {
            let before = if n == 0 { first } else { lefts[n - 1] };
            let after = lefts.get(n).copied().unwrap_or(last);
            let middle = (before.0 + after.0, before.1 + after.1);
            // How far along the middle direction the corner is, for each unit of `by`.
            let share = middle.0 * before.0 + middle.1 * before.1;
            let scale = if share.abs() < 1e-9 { 0.0 } else { by / share };
            Point::new(
                at.x + (middle.0 * scale).round() as i64,
                at.y + (middle.1 * scale).round() as i64,
            )
        })
        .collect()
}

/// A unit step to the left of the way from `a` to `b`.
fn left_of(a: Point, b: Point) -> (f64, f64) {
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let length = dx.hypot(dy).max(1.0);
    (-dy / length, dx / length)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gap(a: (Point, Point), b: (Point, Point)) -> f64 {
        // From the middle of one leg to the line of the other.
        let middle = Point::new((a.0.x + a.1.x) / 2, (a.0.y + a.1.y) / 2);
        let (lx, ly) = left_of(b.0, b.1);
        ((middle.x - b.0.x) as f64 * lx + (middle.y - b.0.y) as f64 * ly).abs()
    }

    #[test]
    fn each_leg_keeps_the_same_distance_through_corners() {
        let path = [
            Point::new(0, 0),
            Point::new(1_000_000, 0),
            Point::new(2_000_000, 1_000_000),
            Point::new(2_000_000, 3_000_000),
        ];
        let moved = offset(&path, 250_000.0);
        for n in 0..3 {
            let distance = gap((moved[n], moved[n + 1]), (path[n], path[n + 1]));
            assert!((distance - 250_000.0).abs() < 2.0, "{n}: {distance}");
        }
        // The inner side of a left turn is shorter.
        let length = |p: &[Point]| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
        assert!(length(&moved) < length(&path));
        assert!(length(&offset(&path, -250_000.0)) > length(&path));
    }
}

//! Whether a closed outline crosses itself, which KiCad cannot fill and a maker cannot cut.

use ecad_model::Point;

/// Whether two pieces that are not neighbours touch. The pieces go round in order, each from the end of the last.
pub(crate) fn crosses_itself(pieces: &[(Point, Point)]) -> bool {
    let n = pieces.len();
    (0..n).any(|i| {
        (i + 2..n)
            .filter(|&j| !(i == 0 && j == n - 1))
            .any(|j| touch(pieces[i], pieces[j]))
    })
}

fn touch((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    if d1 * d2 < 0 && d3 * d4 < 0 {
        return true;
    }
    (d1 == 0 && within(c, d, a))
        || (d2 == 0 && within(c, d, b))
        || (d3 == 0 && within(a, b, c))
        || (d4 == 0 && within(a, b, d))
}

/// Which side of the line from `a` to `b` a point is on.
fn side(a: Point, b: Point, p: Point) -> i128 {
    let (ux, uy) = (i128::from(b.x - a.x), i128::from(b.y - a.y));
    let (vx, vy) = (i128::from(p.x - a.x), i128::from(p.y - a.y));
    (ux * vy - uy * vx).signum()
}

/// Whether a point on the line through `a` and `b` is between them.
fn within(a: Point, b: Point, p: Point) -> bool {
    a.x.min(b.x) <= p.x && p.x <= a.x.max(b.x) && a.y.min(b.y) <= p.y && p.y <= a.y.max(b.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(i64, i64)]) -> Vec<(Point, Point)> {
        let points: Vec<Point> = points.iter().map(|&(x, y)| Point::new(x, y)).collect();
        (0..points.len())
            .map(|i| (points[i], points[(i + 1) % points.len()]))
            .collect()
    }

    #[test]
    fn a_square_does_not_cross_itself_and_a_bow_tie_does() {
        assert!(!crosses_itself(&ring(&[(0, 0), (10, 0), (10, 10), (0, 10)])));
        assert!(crosses_itself(&ring(&[(0, 0), (10, 0), (0, 10), (10, 10)])));
        // A corner that comes back onto another edge touches it.
        assert!(crosses_itself(&ring(&[(0, 0), (10, 0), (10, 10), (5, 0), (0, 10)])));
    }
}

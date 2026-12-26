//! Boxes that together cover an area of any shape, as boxes are quick to compare.

use ecad_model::{Nm, Point, Rect};

/// An area with more levels than this is cut into so many bands of one height instead.
const BANDS: usize = 12;

/// Upright boxes that cover closed rings, where a place is inside if it is within an odd number of them. An area
/// with only level and upright sides is covered exactly.
pub(crate) fn cover(rings: &[Vec<Point>]) -> Vec<Rect> {
    let whole = Rect::around(rings.iter().flatten().copied());
    if whole.is_empty() {
        return Vec::new();
    }
    let mut boxes: Vec<Rect> = Vec::new();
    for band in levels(rings, whole).windows(2) {
        for (left, right) in stretches(rings, band[0], band[1]) {
            let on_top = |b: &&mut Rect| b.max.y == band[0] && b.min.x == left && b.max.x == right;
            match boxes.iter_mut().find(on_top) {
                Some(above) => above.max.y = band[1],
                None => boxes.push(Rect {
                    min: Point::new(left, band[0]),
                    max: Point::new(right, band[1]),
                }),
            }
        }
    }
    boxes
}

fn levels(rings: &[Vec<Point>], whole: Rect) -> Vec<Nm> {
    let mut levels: Vec<Nm> = rings.iter().flatten().map(|p| p.y).collect();
    levels.sort_unstable();
    levels.dedup();
    if levels.len() <= BANDS {
        return levels;
    }
    let height = whole.max.y - whole.min.y;
    let mut even: Vec<Nm> = (0..=BANDS as Nm)
        .map(|n| whole.min.y + height * n / BANDS as Nm)
        .collect();
    even.dedup();
    even
}

/// From where to where there is any of the area between two levels.
fn stretches(rings: &[Vec<Point>], top: Nm, bottom: Nm) -> Vec<(Nm, Nm)> {
    let sides = || {
        let next = |ring: &'_ [Point]| {
            ring.iter()
                .copied()
                .cycle()
                .skip(1)
                .take(ring.len())
                .collect::<Vec<_>>()
        };
        rings.iter().flat_map(move |ring| ring.iter().copied().zip(next(ring)))
    };
    let mut found = Vec::new();
    for (a, b) in sides().map(|(a, b)| if a.y <= b.y { (a, b) } else { (b, a) }) {
        if b.y > top && a.y < bottom {
            let at = |y: Nm| (a.x as f64 + (b.x - a.x) as f64 * (y - a.y) as f64 / (b.y - a.y) as f64).round() as Nm;
            let (one, other) = (at(a.y.max(top)), at(b.y.min(bottom)));
            found.push((one.min(other), one.max(other)));
        }
    }
    // No corner is on this line, unless the band is of one height with others.
    let middle = (top + bottom) as f64 / 2.0;
    let mut crossings: Vec<Nm> = sides()
        .filter(|(a, b)| (a.y as f64 > middle) != (b.y as f64 > middle))
        .map(|(a, b)| (a.x as f64 + (b.x - a.x) as f64 * (middle - a.y as f64) / (b.y - a.y) as f64).round() as Nm)
        .collect();
    crossings.sort_unstable();
    found.extend(crossings.as_chunks::<2>().0.iter().map(|pair| (pair[0], pair[1])));
    joined(found)
}

fn joined(mut stretches: Vec<(Nm, Nm)>) -> Vec<(Nm, Nm)> {
    stretches.sort_unstable();
    let mut out: Vec<(Nm, Nm)> = Vec::new();
    for (left, right) in stretches {
        match out.last_mut() {
            Some(last) if left <= last.1 => last.1 = last.1.max(right),
            _ => out.push((left, right)),
        }
    }
    out.retain(|(left, right)| left < right);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(Nm, Nm)]) -> Vec<Point> {
        points.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    fn area(boxes: &[Rect]) -> i64 {
        boxes.iter().map(|b| (b.max.x - b.min.x) * (b.max.y - b.min.y)).sum()
    }

    #[test]
    fn straight_shapes_are_covered_exactly() {
        let square = ring(&[(0, 0), (10, 0), (10, 10), (0, 10)]);
        assert_eq!(
            cover(std::slice::from_ref(&square)),
            [Rect::around([Point::ZERO, Point::new(10, 10)])]
        );
        let angle = ring(&[(0, 0), (10, 0), (10, 4), (3, 4), (3, 10), (0, 10)]);
        assert_eq!(area(&cover(&[angle])), 40 + 18);
        let hole = ring(&[(4, 4), (6, 4), (6, 6), (4, 6)]);
        assert_eq!(area(&cover(&[square, hole])), 100 - 4);
    }

    #[test]
    fn round_shapes_are_covered_whole_and_little_more() {
        let around: Vec<Point> = (0..64)
            .map(|n| {
                let angle = f64::from(n) / 64.0 * std::f64::consts::TAU;
                Point::new((angle.cos() * 1e6) as Nm, (angle.sin() * 1e6) as Nm)
            })
            .collect();
        let boxes = cover(std::slice::from_ref(&around));
        assert!(around.iter().all(|&p| boxes.iter().any(|b| b.contains(p))));
        let circle = std::f64::consts::PI * 1e12;
        assert!((1.0..1.2).contains(&(area(&boxes) as f64 / circle)));
        assert!(cover(&[]).is_empty() && cover(&[vec![Point::ZERO]]).is_empty());
    }
}

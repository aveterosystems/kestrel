//! Areas filled with slanted lines.
//!
//! Ported from SHAPE_POLY_SET::GenerateHatchLines in KiCad's
//! libs/kimath/src/geometry/shape_poly_set.cpp and EDA_SHAPE::UpdateHatching in common/eda_shape.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{Fill, Nm, Point, Rect};

use super::Ink;
use super::shapes::edges;

pub(super) fn lines(rings: &[Vec<Point>], fill: Fill, width: Nm) -> Vec<Ink> {
    let slopes: &[i64] = match fill {
        Fill::None | Fill::Solid => &[],
        Fill::Hatch => &[-1],
        Fill::ReverseHatch => &[1],
        Fill::CrossHatch => &[1, -1],
    };
    let bounds = Rect::around(rings.iter().flatten().copied());
    if bounds.is_empty() {
        return vec![];
    }
    let size = bounds.max - bounds.min;
    let pitch = (width * 10).max(size.x.max(size.y) / 100).max(1);
    let sloped = slopes.iter().flat_map(|&slope| cut_lines(rings, slope, pitch));
    sloped.map(|(start, end)| Ink::Line { start, end, width }).collect()
}

/// Lines of one slope, cut to the outline.
fn cut_lines(rings: &[Vec<Point>], slope: i64, pitch: Nm) -> Vec<(Point, Point)> {
    // Every line has the same y - slope * x, so measure each corner by that.
    let level = |p: Point| p.y - slope * p.x;
    let mut hits: Vec<(i64, f64)> = vec![];
    for (a, b) in rings.iter().flat_map(|r| edges(r)) {
        let (la, lb) = (level(a), level(b));
        let (low, high) = (la.min(lb), la.max(lb));
        let mut k = low.div_euclid(pitch) + i64::from(low.rem_euclid(pitch) != 0);
        // The upper end belongs to the next edge, so a line through a corner counts once.
        while k * pitch < high {
            let t = (k * pitch - la) as f64 / (lb - la) as f64;
            hits.push((k, a.x as f64 + t * (b.x - a.x) as f64));
            k += 1;
        }
    }
    hits.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
    let mut out = vec![];
    for line in hits.chunk_by(|p, q| p.0 == q.0) {
        // A line that only touches a corner has no length.
        for pair in line.as_chunks::<2>().0.iter().filter(|p| p[0].1 != p[1].1) {
            let at = |x: f64| Point::new(x.round() as Nm, (x * slope as f64).round() as Nm + line[0].0 * pitch);
            out.push((at(pair[0].1), at(pair[1].1)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::MM;

    #[test]
    fn hatching_stays_inside_and_skips_holes() {
        let square = |r: f64| {
            [(-r, -r), (r, -r), (r, r), (-r, r)]
                .map(|(x, y)| Point::mm(x, y))
                .to_vec()
        };
        let lines = lines(&[square(5.0), square(2.0)], Fill::CrossHatch, MM / 10);
        assert!(lines.len() > 30);
        for line in lines {
            let Ink::Line { start, end, .. } = line else {
                unreachable!()
            };
            let mid = Point::new((start.x + end.x) / 2, (start.y + end.y) / 2);
            let reach = mid.x.abs().max(mid.y.abs());
            assert!(reach < 5 * MM && reach > 2 * MM - 2, "{mid:?}");
            assert_eq!((end.y - start.y).abs(), (end.x - start.x).abs());
        }
    }
}

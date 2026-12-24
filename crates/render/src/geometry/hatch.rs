//! Areas filled with diagonal lines.

use ecad_model::*;

use super::edges;

/// Diagonal lines cut to an outline. Ported from SHAPE_POLY_SET::GenerateHatchLines in KiCad's
/// libs/kimath/src/geometry/shape_poly_set.cpp and EDA_SHAPE::UpdateHatching in common/eda_shape.cpp.
/// Copyright The KiCad Developers.
pub(crate) fn hatch_lines(rings: &[Vec<Point>], slopes: &[i64], pitch: Nm) -> Vec<(Point, Point)> {
    let bounds = Rect::around(rings.iter().flatten().copied());
    if bounds.is_empty() {
        return vec![];
    }
    let size = bounds.max - bounds.min;
    let pitch = pitch.max(size.x.max(size.y) / 100).max(1);
    slopes
        .iter()
        .flat_map(|&slope| {
            let mut hits = hits(rings, slope, pitch);
            hits.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
            lines(&hits, slope, pitch)
        })
        .collect()
}

/// Where lines `pitch` apart cross the outline: which line it is, and how far across.
fn hits(rings: &[Vec<Point>], slope: i64, pitch: Nm) -> Vec<(i64, f64)> {
    // Every line has the same y - slope * x, so measure each corner by that.
    let level = |p: Point| p.y - slope * p.x;
    let mut hits = vec![];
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
    hits
}

/// Joins sorted hits in pairs, from where a line enters to where it leaves.
fn lines(hits: &[(i64, f64)], slope: i64, pitch: Nm) -> Vec<(Point, Point)> {
    let mut out = vec![];
    for line in hits.chunk_by(|p, q| p.0 == q.0) {
        // A line that only touches a corner has no length.
        for pair in line.as_chunks::<2>().0.iter().filter(|p| p[0].1 != p[1].1) {
            let p = |x: f64| Point::new(x.round() as Nm, (x * slope as f64).round() as Nm + line[0].0 * pitch);
            out.push((p(pair[0].1), p(pair[1].1)));
        }
    }
    out
}

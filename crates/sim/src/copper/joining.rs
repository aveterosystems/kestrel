//! Joining outlines that overlap.

use ecad_model::Point;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{Overlay, ShapeType};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;

use super::Outlines;

/// One set of outlines that never overlap, whatever overlapped before.
pub(crate) fn join(rings: &[Vec<Point>], rule: FillRule) -> Outlines {
    pieces(rings, rule).into_iter().flatten().collect()
}

/// The same, as one set of outlines for each piece of copper: the outside first, then its holes.
pub(crate) fn pieces(rings: &[Vec<Point>], rule: FillRule) -> Vec<Outlines> {
    let Some(&origin) = rings.iter().flatten().next() else {
        return vec![];
    };
    let mut overlay = Overlay::<i64>::new(rings.iter().map(Vec::len).sum());
    for ring in rings.iter().filter(|r| r.len() > 2) {
        let to = |p: &Point| IntPoint::new(p.x - origin.x, p.y - origin.y);
        // Every piece has to turn the same way, or two that overlap would cancel out.
        if rule == FillRule::NonZero && doubled_area(ring) < 0.0 {
            overlay.add_path_iter(ring.iter().rev().map(to), ShapeType::Subject);
        } else {
            overlay.add_path_iter(ring.iter().map(to), ShapeType::Subject);
        }
    }
    let back = |p: IntPoint<i64>| Point::new(p.x + origin.x, p.y + origin.y);
    let joined = overlay.overlay(OverlayRule::Subject, rule);
    joined
        .into_iter()
        .map(|p| p.into_iter().map(|ring| ring.into_iter().map(back).collect()).collect())
        .collect()
}

/// What two sets of outlines share, or what of the first the second leaves over. Neither overlaps itself.
pub(crate) fn combined(first: &Outlines, second: &Outlines, rule: OverlayRule) -> Outlines {
    let Some(&origin) = first.iter().flatten().next() else {
        return vec![];
    };
    let mut overlay = Overlay::<i64>::new(first.iter().chain(second).map(Vec::len).sum());
    let to = |p: &Point| IntPoint::new(p.x - origin.x, p.y - origin.y);
    for (rings, kind) in [(first, ShapeType::Subject), (second, ShapeType::Clip)] {
        rings.iter().for_each(|r| overlay.add_path_iter(r.iter().map(to), kind));
    }
    let left = overlay.overlay(rule, FillRule::EvenOdd).into_iter().flatten();
    let back = |p: IntPoint<i64>| Point::new(p.x + origin.x, p.y + origin.y);
    left.map(|ring| ring.into_iter().map(back).collect()).collect()
}

/// Square metres inside some outlines that do not overlap, with holes the other way round.
pub(crate) fn area(rings: &Outlines) -> f64 {
    rings.iter().map(|r| doubled_area(r)).sum::<f64>().abs() / 2.0 * 1e-18
}

/// Runs an outline and its holes together, there and back along cuts that hold no area. Holes then
/// survive being joined with other pieces.
pub(super) fn cut(piece: Outlines) -> Vec<Point> {
    let start = piece.iter().flatten().next().copied();
    let mut out = Vec::new();
    for ring in piece {
        let first = ring.first().copied();
        out.extend(ring);
        out.extend(first);
        out.extend(start);
    }
    out
}

/// Twice the area, positive one way round and negative the other.
pub(super) fn doubled_area(ring: &[Point]) -> f64 {
    let Some(&o) = ring.first() else { return 0.0 };
    let cross = |a: Point, b: Point| (a.x - o.x) as f64 * (b.y - o.y) as f64 - (b.x - o.x) as f64 * (a.y - o.y) as f64;
    ring.windows(2).map(|w| cross(w[0], w[1])).sum()
}

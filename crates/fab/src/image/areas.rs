//! Joining, cutting and growing filled areas.

use std::f64::consts::TAU;

use ecad_model::{Nm, Point, Polygon};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{Overlay, ShapeType};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::{IntLineJoin, IntOutlineStyle};
use i_overlay::mesh::math::MathMode;

/// How far a curve may stray from the true one where it has to become straight lines.
pub(crate) const TOLERANCE: Nm = 1000;

type Ring = Vec<IntPoint<i64>>;

/// Everything covered by at least one of the areas.
pub(crate) fn union(areas: &[Polygon]) -> Vec<Polygon> {
    combine(areas, &[], OverlayRule::Subject)
}

pub(crate) fn difference(areas: &[Polygon], less: &[Polygon]) -> Vec<Polygon> {
    combine(areas, less, OverlayRule::Difference)
}

pub(crate) fn intersection(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    combine(a, b, OverlayRule::Intersect)
}

/// The areas grown by `by` with round corners, or shrunk when it is below zero.
pub(crate) fn offset(areas: &[Polygon], by: Nm) -> Vec<Polygon> {
    let rings: Vec<Ring> = union(areas).iter().flat_map(rings).collect();
    let step = (1.0 - TOLERANCE as f64 / by.abs().max(TOLERANCE) as f64).acos() * 2.0;
    let round = ArcOptions {
        max_step: Angle::from_bits((step / TAU * 2f64.powi(32)) as u32),
        ..Default::default()
    };
    let style = IntOutlineStyle::new(by)
        .line_join(IntLineJoin::Round(round))
        .math(MathMode::Float);
    rings.outline(&style).map(polygons).unwrap_or_default()
}

fn combine(a: &[Polygon], b: &[Polygon], rule: OverlayRule) -> Vec<Polygon> {
    let mut overlay = Overlay::<i64>::new(0);
    for (areas, side) in [(a, ShapeType::Subject), (b, ShapeType::Clip)] {
        for ring in areas.iter().flat_map(rings) {
            overlay.add_contour(&ring, side);
        }
    }
    polygons(overlay.overlay(rule, FillRule::NonZero))
}

/// The rings of an area with the outside anticlockwise and the holes clockwise.
fn rings(area: &Polygon) -> impl Iterator<Item = Ring> {
    area.iter().enumerate().map(|(i, ring)| {
        let mut out: Ring = ring.iter().map(|p| IntPoint::new(p.x, p.y)).collect();
        if (twice_area(ring) < 0) == (i == 0) {
            out.reverse();
        }
        out
    })
}

fn polygons(shapes: Vec<Vec<Ring>>) -> Vec<Polygon> {
    let points = |ring: Ring| ring.iter().map(|p| Point::new(p.x, p.y)).collect();
    shapes
        .into_iter()
        .map(|shape| shape.into_iter().map(points).collect())
        .collect()
}

/// Twice the area of a ring, above zero when it runs from +x towards +y.
pub(crate) fn twice_area(ring: &[Point]) -> i128 {
    let mut sum = 0;
    let mut last = ring.last().copied().unwrap_or_default();
    for &p in ring {
        sum += i128::from(last.x) * i128::from(p.y) - i128::from(p.x) * i128::from(last.y);
        last = p;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(from: Nm, to: Nm) -> Vec<Point> {
        [(from, from), (to, from), (to, to), (from, to)]
            .map(|(x, y)| Point::new(x, y))
            .to_vec()
    }

    fn size(areas: &[Polygon]) -> i128 {
        areas.iter().flatten().map(|r| twice_area(r)).sum::<i128>() / 2
    }

    #[test]
    fn holes_stay_holes_whichever_way_they_are_drawn() {
        let mut hole = square(2_000_000, 4_000_000);
        for _ in 0..2 {
            hole.reverse();
            let ring = vec![square(0, 6_000_000), hole.clone()];
            assert_eq!(size(&union(&[ring])), 32_000_000_000_000);
        }
    }

    #[test]
    fn growing_rounds_the_corners_and_shrinking_keeps_them() {
        let one = [vec![square(0, 1_000_000)]];
        let grown = size(&offset(&one, 100_000)) as f64;
        let exact = 1e12 + 4e11 + std::f64::consts::PI * 1e10;
        assert!((grown / exact - 1.0).abs() < 1e-3, "{grown} {exact}");
        assert_eq!(size(&offset(&one, -100_000)), 640_000_000_000);
    }
}

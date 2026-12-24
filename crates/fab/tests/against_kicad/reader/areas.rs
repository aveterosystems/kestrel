//! Joining and comparing filled areas. Lengths are nanometres, with y pointing up.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{Overlay, ShapeType};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use rstar::primitives::{GeomWithData, Line};
use rstar::{PointDistance, RTree};

pub type Spot = (f64, f64);
pub type Ring = Vec<IntPoint<i64>>;
pub type Area = Vec<Ring>;

pub fn ring(spots: impl IntoIterator<Item = Spot>) -> Ring {
    let mut out: Ring = spots
        .into_iter()
        .map(|(x, y)| IntPoint::new(x.round() as i64, y.round() as i64))
        .collect();
    if signed_area(&out) < 0.0 {
        out.reverse();
    }
    out
}

/// Above zero when it runs anticlockwise.
pub fn signed_area(ring: &[IntPoint<i64>]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let twice: i128 = ring
        .iter()
        .zip(next)
        .map(|(a, b)| i128::from(a.x) * i128::from(b.y) - i128::from(b.x) * i128::from(a.y))
        .sum();
    twice as f64 / 2.0
}

pub fn size(rings: &[Ring]) -> f64 {
    rings.iter().map(|r| signed_area(r)).sum()
}

/// How far a curve is from its straight pieces at most.
const TOLERANCE: f64 = 1000.0;

fn steps(radius: f64, by: f64) -> usize {
    let step = 2.0 * (1.0 - (TOLERANCE / radius).min(1.0)).acos();
    (by.abs() / step.min(0.8)).ceil().max(1.0) as usize
}

/// Points on an arc, both ends included.
pub fn arc((cx, cy): Spot, radius: f64, from: f64, by: f64) -> Vec<Spot> {
    let n = steps(radius, by);
    (0..=n)
        .map(|i| from + by * i as f64 / n as f64)
        .map(|a| (cx + radius * a.cos(), cy + radius * a.sin()))
        .collect()
}

pub fn disc(centre: Spot, width: f64) -> Ring {
    // Whole steps from the right, so equal circles are equal polygons.
    let mut points = arc(centre, width / 2.0, 0.0, std::f64::consts::TAU);
    points.pop();
    ring(points)
}

/// A line with round ends.
pub fn capsule(a: Spot, b: Spot, width: f64) -> Ring {
    let way = (b.1 - a.1).atan2(b.0 - a.0);
    let half = std::f64::consts::PI;
    let mut points = arc(b, width / 2.0, way - half / 2.0, half);
    points.extend(arc(a, width / 2.0, way + half / 2.0, half));
    ring(points)
}

/// A round line with round ends. It turns by half a circle at most.
fn bow(centre: Spot, radius: f64, from: f64, by: f64, width: f64) -> Vec<Ring> {
    let half = width / 2.0;
    if radius <= half {
        let points = arc(centre, radius, from, by);
        return points.windows(2).map(|w| capsule(w[0], w[1], width)).collect();
    }
    let turn = std::f64::consts::PI.copysign(by);
    let end = |angle: f64| (centre.0 + radius * angle.cos(), centre.1 + radius * angle.sin());
    let mut points = arc(centre, radius + half, from, by);
    points.extend(arc(end(from + by), half, from + by, turn));
    points.extend(arc(centre, radius - half, from + by, -by));
    points.extend(arc(end(from), half, from + turn, turn));
    vec![ring(points)]
}

/// A round line of any length.
pub fn thick_arc(centre: Spot, radius: f64, from: f64, by: f64, width: f64) -> Vec<Ring> {
    let parts = (by.abs() / 3.0).ceil().max(1.0);
    let step = by / parts;
    (0..parts as usize)
        .flat_map(|i| bow(centre, radius, from + step * i as f64, step, width))
        .collect()
}

pub fn combine(a: &[Ring], b: &[Ring], rule: OverlayRule) -> Vec<Ring> {
    let mut overlay = Overlay::<i64>::new(0);
    a.iter().for_each(|r| overlay.add_contour(r, ShapeType::Subject));
    b.iter().for_each(|r| overlay.add_contour(r, ShapeType::Clip));
    overlay.overlay(rule, FillRule::NonZero).concat()
}

/// Joins in small groups first, as neighbours in a file often overlap many times over. The rings of one
/// shape stay together, as a hole means nothing without what is around it.
pub fn union(shapes: &[Area]) -> Area {
    if shapes.len() <= 200 {
        return combine(&shapes.concat(), &[], OverlayRule::Subject);
    }
    let groups = shapes.chunks(shapes.len().div_ceil(8).max(100));
    let joined: Vec<Area> = groups.map(union).collect();
    combine(&joined.concat(), &[], OverlayRule::Subject)
}

type Edges = RTree<GeomWithData<Line<[f64; 2]>, ()>>;

fn edges(rings: &[Ring]) -> Edges {
    let point = |p: IntPoint<i64>| [p.x as f64, p.y as f64];
    let lines = rings.iter().flat_map(|r| {
        let next = r.iter().cycle().skip(1);
        r.iter().zip(next).map(move |(&a, &b)| Line::new(point(a), point(b)))
    });
    RTree::bulk_load(lines.map(|l| GeomWithData::new(l, ())).collect())
}

/// How two pictures of one thing differ.
#[derive(Clone, Debug, Default)]
pub struct Difference {
    /// The area only one of them has, as a share of the second.
    pub share: f64,
    /// Square millimetres that only the first has, and only the second.
    pub extra: f64,
    pub missing: f64,
    /// How far the edge of one is from the edge of the other at most, in micrometres.
    pub distance: f64,
    /// Where that is, in millimetres.
    pub at: (f64, f64),
}

/// Pieces smaller than a square micrometre come from rounding, such as a hole of 1 nm in a dot.
const SLIVER: f64 = 1e6;

/// Compares two joined areas.
pub fn difference(a: &[Ring], b: &[Ring]) -> Difference {
    let only = combine(a, b, OverlayRule::Xor);
    let area = size(&only);
    let whole = size(b);
    let mut out = Difference {
        share: if area == 0.0 { 0.0 } else { area / whole.max(1.0) },
        extra: size(&combine(a, b, OverlayRule::Difference)) / 1e12,
        missing: size(&combine(b, a, OverlayRule::Difference)) / 1e12,
        ..Default::default()
    };
    if only.is_empty() {
        return out;
    }
    let trees = [edges(a), edges(b)];
    for p in only.iter().filter(|r| signed_area(r).abs() > SLIVER).flatten() {
        let spot = [p.x as f64, p.y as f64];
        let far = trees.iter().map(|t| {
            let near = t.nearest_neighbor(spot);
            near.map_or(f64::INFINITY, |l| l.distance_2(&spot).sqrt() / 1000.0)
        });
        let far = far.fold(0.0, f64::max);
        if far > out.distance {
            (out.distance, out.at) = (far, (p.x as f64 / 1e6, p.y as f64 / 1e6));
        }
    }
    out
}

#[test]
fn a_shifted_square_differs_by_its_shift() {
    let square = |x: f64| ring([(x, 0.0), (x + 1e6, 0.0), (x + 1e6, 1e6), (x, 1e6)]);
    let d = difference(&[square(0.0)], &[square(1e4)]);
    assert!(
        (d.share - 0.02).abs() < 1e-9 && (d.distance - 10.0).abs() < 1e-6,
        "{d:?}"
    );
}

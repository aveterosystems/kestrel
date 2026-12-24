//! Outlines as polygons, for what is only seen on all the copper of a net together.
//!
//! This is the only place that knows which polygon library does the work.

use clipper2_rust::{
    ClipType, Clipper64, EndType, FillRule, JoinType, Path64, Paths64, Point64, Rect64, inflate_paths_64, rect_clip_64,
};
use ecad_model::{Nm, Point, Rect};
use ecad_rules::shape::{Core, Outline, Part, twice_area};

/// How far the lines that stand for a curve may be from it. This is `m_MaxError` of KiCad.
pub(super) const CURVE_ERROR: Nm = 5000;

/// Closed lines that do not cross. Outlines have a positive area and holes a negative one.
pub(super) type Rings = Vec<Vec<Point>>;

/// Everything inside any of these outlines.
pub(super) fn union<'a>(outlines: impl IntoIterator<Item = &'a Outline>) -> Rings {
    let parts = outlines.into_iter().flat_map(|outline| &outline.parts);
    let paths = parts.flat_map(paths_of).map(turned_out).collect();
    from_paths(joined(&paths, FillRule::NonZero))
}

/// What is inside a box as well as inside any of these outlines.
pub(super) fn union_within<'a>(outlines: impl IntoIterator<Item = &'a Outline>, window: &Rect) -> Rings {
    let window = Rect64::new(window.min.x, window.min.y, window.max.x, window.max.y);
    let parts = outlines.into_iter().flat_map(|outline| &outline.parts);
    let paths: Paths64 = parts.flat_map(paths_of).map(turned_out).collect();
    let paths = rect_clip_64(&window, &paths);
    from_paths(joined(&paths, FillRule::NonZero))
}

fn joined(paths: &Paths64, rule: FillRule) -> Paths64 {
    let mut clipper = Clipper64::new();
    clipper.add_subject(paths);
    let mut joined = Paths64::new();
    clipper.execute(ClipType::Union, rule, &mut joined, None);
    joined
}

/// All shapes have to run the same way round to add up.
fn turned_out(mut path: Path64) -> Path64 {
    let ring: Vec<Point> = path.iter().map(|p| Point::new(p.x, p.y)).collect();
    if twice_area(&ring) < 0.0 {
        path.reverse();
    }
    path
}

fn paths_of(part: &Part) -> Paths64 {
    let grown = |points: &[Point], end| {
        let paths = vec![to_path(points)];
        inflate_paths_64(&paths, part.radius, JoinType::Round, end, 2.0, CURVE_ERROR as f64)
    };
    match &part.core {
        Core::Point(p) => vec![to_path(&around_line(*p, *p, part.radius))],
        Core::Line(a, b) => vec![to_path(&around_line(*a, *b, part.radius))],
        Core::Arc(arc, _) => grown(&arc.flatten(CURVE_ERROR), EndType::Round),
        Core::Area(area) => {
            let rings: Paths64 = area.rings().iter().map(|ring| to_path(ring)).collect();
            let rings = match rings.len() {
                1 => rings,
                _ => joined(&rings, FillRule::EvenOdd),
            };
            match part.radius > 0.0 {
                true => inflate_paths_64(
                    &rings,
                    part.radius,
                    JoinType::Round,
                    EndType::Polygon,
                    2.0,
                    CURVE_ERROR as f64,
                ),
                false => rings,
            }
        }
    }
}

/// Everything within `radius` of a line, and a little more, so that nothing of a curve is lost.
fn around_line(a: Point, b: Point, radius: f64) -> Vec<Point> {
    use std::f64::consts::PI;
    let error = (CURVE_ERROR as f64 / radius.max(1.0)).min(0.5);
    let steps = (PI / (2.0 * (1.0 - error).acos())).ceil().max(4.0) as usize;
    let outside = radius / (PI / (2 * steps) as f64).cos();
    let along = ((b.y - a.y) as f64).atan2((b.x - a.x) as f64);
    let half = |centre: Point, from: f64| {
        // Half a step in, so that the flat sides touch the straight ones.
        (0..steps).map(move |n| {
            let angle = from + PI * (n as f64 + 0.5) / steps as f64;
            let (sin, cos) = angle.sin_cos();
            Point::new(
                centre.x + (cos * outside).round() as Nm,
                centre.y + (sin * outside).round() as Nm,
            )
        })
    };
    half(b, along - PI / 2.0).chain(half(a, along + PI / 2.0)).collect()
}

fn to_path(points: &[Point]) -> Path64 {
    points.iter().map(|p| Point64::new(p.x, p.y)).collect()
}

fn from_paths(paths: Paths64) -> Rings {
    let ring = |path: Path64| path.into_iter().map(|p| Point::new(p.x, p.y)).collect();
    paths.into_iter().map(ring).collect()
}

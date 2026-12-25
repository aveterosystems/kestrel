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

/// The same for the round ends of tracks and for vias. It is less, so that two that only just touch
/// have a narrow side in common.
const END_ERROR: f64 = 1000.0;

/// The same where a few outlines are measured to the nanometre.
const LEAST_ERROR: Nm = 10;

/// Closed lines that do not cross. Outlines have a positive area and holes a negative one.
pub(super) type Rings = Vec<Vec<Point>>;

/// Everything inside any of these outlines.
pub(super) fn union<'a>(outlines: impl IntoIterator<Item = &'a Outline>) -> Rings {
    let parts = outlines.into_iter().flat_map(|outline| &outline.parts);
    let paths = parts.flat_map(roughly).collect();
    from_paths(joined(&paths, FillRule::NonZero))
}

/// What is inside a box as well as inside any of these outlines.
pub(super) fn union_within<'a>(outlines: impl IntoIterator<Item = &'a Outline>, window: &Rect) -> Rings {
    let parts = outlines.into_iter().flat_map(|outline| &outline.parts);
    let near = parts.filter(|part| part.bounds().intersects(window));
    let paths = near.flat_map(|part| match &part.core {
        // All that is far away of a large zone is left out before anything else is done with it.
        Core::Area(area) if part.radius == 0.0 => roughly(&Part::area(area.near(window), 0.0)),
        _ => roughly(part),
    });
    let paths: Paths64 = paths.collect();
    let window = Rect64::new(window.min.x, window.min.y, window.max.x, window.max.y);
    let paths = rect_clip_64(&window, &paths);
    from_paths(joined(&paths, FillRule::NonZero))
}

/// What is inside both, to ten nanometres.
pub(super) fn shared(a: &Outline, b: &Outline) -> Outline {
    combined(ClipType::Intersection, a, b)
}

/// What is inside `a` and not inside `b`, to ten nanometres.
pub(super) fn without(a: &Outline, b: &Outline) -> Outline {
    combined(ClipType::Difference, a, b)
}

fn combined(how: ClipType, a: &Outline, b: &Outline) -> Outline {
    let [a, b] = [a, b].map(|outline| {
        let paths = outline.parts.iter().flat_map(finely).collect();
        joined(&paths, FillRule::NonZero)
    });
    let mut clipper = Clipper64::new();
    clipper.add_subject(&a);
    clipper.add_clip(&b);
    let mut paths = Paths64::new();
    clipper.execute(how, FillRule::NonZero, &mut paths, None);
    match paths.is_empty() {
        true => Outline::default(),
        false => Outline::new(vec![Part::area(from_paths(paths), 0.0)]),
    }
}

fn joined(paths: &Paths64, rule: FillRule) -> Paths64 {
    let mut clipper = Clipper64::new();
    clipper.add_subject(paths);
    let mut joined = Paths64::new();
    clipper.execute(ClipType::Union, rule, &mut joined, None);
    joined
}

/// All outlines have to run the same way round to add up.
fn turned_out(mut path: Path64) -> Path64 {
    let ring: Vec<Point> = path.iter().map(|p| Point::new(p.x, p.y)).collect();
    if twice_area(&ring) < 0.0 {
        path.reverse();
    }
    path
}

fn roughly(part: &Part) -> Paths64 {
    paths_of(part, CURVE_ERROR, END_ERROR)
}

fn finely(part: &Part) -> Paths64 {
    paths_of(part, LEAST_ERROR, LEAST_ERROR as f64)
}

fn paths_of(part: &Part, curve_error: Nm, end_error: f64) -> Paths64 {
    let grown = |points: &[Point], end| {
        let paths = vec![to_path(points)];
        inflate_paths_64(&paths, part.radius, JoinType::Round, end, 2.0, curve_error as f64)
    };
    match &part.core {
        Core::Point(p) => vec![to_path(&around_line(*p, *p, part.radius, end_error))],
        Core::Line(a, b) => vec![to_path(&around_line(*a, *b, part.radius, end_error))],
        Core::Arc(arc, _) => grown(&arc.flatten(curve_error), EndType::Round),
        Core::Area(area) => {
            let rings: Paths64 = area.rings().iter().map(|ring| to_path(ring)).collect();
            let rings = match rings.len() {
                1 => rings.into_iter().map(turned_out).collect(),
                // This turns holes the other way.
                _ => joined(&rings, FillRule::EvenOdd),
            };
            match part.radius > 0.0 {
                true => inflate_paths_64(
                    &rings,
                    part.radius,
                    JoinType::Round,
                    EndType::Polygon,
                    2.0,
                    curve_error as f64,
                ),
                false => rings,
            }
        }
    }
}

/// Everything within `radius` of a line, and a little more, so that nothing of a curve is lost.
fn around_line(a: Point, b: Point, radius: f64, error: f64) -> Vec<Point> {
    use std::f64::consts::PI;
    let error = (error / radius.max(1.0)).min(0.5);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn square(from: f64, side: f64) -> Vec<Point> {
        let to = from + side;
        [(from, from), (to, from), (to, to), (from, to)]
            .map(|(x, y)| Point::mm(x, y))
            .to_vec()
    }

    /// In square millimetres.
    fn size(rings: &Rings) -> f64 {
        rings.iter().map(|ring| twice_area(ring)).sum::<f64>() / 2e12
    }

    #[test]
    fn holes_stay_open_and_what_overlaps_counts_once() {
        let frame = Outline::new(vec![Part::area(vec![square(0.0, 9.0), square(2.0, 5.0)], 0.0)]);
        let corner = Outline::new(vec![Part::area(vec![square(8.0, 2.0)], 0.0)]);
        assert_eq!(size(&union([&frame])), 81.0 - 25.0);
        assert_eq!(size(&union([&frame, &corner])), 81.0 - 25.0 + 3.0);
        let window = Rect::around([Point::mm(0.0, 0.0), Point::mm(3.0, 3.0)]);
        assert_eq!(size(&union_within([&frame, &corner], &window)), 9.0 - 1.0);
    }

    #[test]
    fn what_is_shared_and_what_is_left_make_up_the_whole() {
        let disc = |x: f64| Outline::new(vec![Part::new(Core::Point(Point::mm(x, 0.0)), 1e6)]);
        let area = |outline: &Outline| match outline.parts.first().map(|part| &part.core) {
            Some(Core::Area(area)) => size(&area.rings().to_vec()),
            _ => 0.0,
        };
        let (both, left) = (shared(&disc(0.0), &disc(1.0)), without(&disc(0.0), &disc(1.0)));
        // Two circles that go through each other's middle.
        let lens = 2.0 * std::f64::consts::PI / 3.0 - 3f64.sqrt() / 2.0;
        assert!((area(&both) - lens).abs() < 1e-3, "{}", area(&both));
        assert!(
            (area(&left) + lens - std::f64::consts::PI).abs() < 1e-3,
            "{}",
            area(&left)
        );
        assert!(shared(&disc(0.0), &disc(3.0)).is_empty() && without(&disc(0.0), &disc(0.0)).is_empty());
    }

    #[test]
    fn round_ends_are_drawn_no_smaller_than_they_are() {
        let track = Outline::new(vec![Part::new(Core::Line(Point::ZERO, Point::mm(10.0, 0.0)), 5e5)]);
        let exact = 10.0 + std::f64::consts::PI / 4.0;
        let drawn = size(&union([&track]));
        assert!(drawn >= exact && drawn < exact + 0.01, "{drawn}");
    }
}

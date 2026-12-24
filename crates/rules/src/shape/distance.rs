//! The shortest way between two parts of outlines.

use ecad_model::{Arc3, Nm, Point, Rect, Sweep};

use super::area::{Area, Side};
use super::{Core, Part};

/// The shortest way between two outlines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    /// Zero when they touch or overlap.
    pub distance: f64,
    /// Where the way starts and ends, on the middle lines of the two.
    pub from: Point,
    pub to: Point,
}

impl Near {
    fn new(from: Point, to: Point) -> Self {
        Self {
            distance: from.distance(to),
            from,
            to,
        }
    }

    fn turned(self) -> Self {
        Self {
            distance: self.distance,
            from: self.to,
            to: self.from,
        }
    }
}

/// Between two parts, if it is below `limit`.
pub(super) fn between(a: &Part, b: &Part, limit: f64) -> Option<Near> {
    let brushes = a.radius + b.radius;
    let near = cores(&a.core, &b.core, limit + brushes)?;
    let distance = (near.distance - brushes).max(0.0);
    (distance < limit).then_some(Near { distance, ..near })
}

fn cores(a: &Core, b: &Core, limit: f64) -> Option<Near> {
    let near = match (a, b) {
        (Core::Area(a), Core::Area(b)) => return areas(a, b, limit),
        (Core::Area(area), other) => return area_to_simple(area, other, limit),
        (other, Core::Area(area)) => return area_to_simple(area, other, limit).map(Near::turned),
        (Core::Point(a), Core::Point(b)) => Near::new(*a, *b),
        (Core::Point(p), Core::Line(c, d)) => Near::new(*p, on_line(*p, *c, *d)),
        (Core::Line(a, b), Core::Point(p)) => Near::new(on_line(*p, *a, *b), *p),
        (Core::Line(a, b), Core::Line(c, d)) => lines((*a, *b), (*c, *d)),
        (Core::Point(p), Core::Arc(arc, s)) => Near::new(*p, on_arc(*p, arc, s)),
        (Core::Arc(arc, s), Core::Point(p)) => Near::new(on_arc(*p, arc, s), *p),
        (Core::Line(a, b), Core::Arc(arc, s)) => line_to_arc((*a, *b), arc, s),
        (Core::Arc(arc, s), Core::Line(a, b)) => line_to_arc((*a, *b), arc, s).turned(),
        (Core::Arc(a, s), Core::Arc(b, t)) => arcs((a, s), (b, t)),
    };
    (near.distance < limit).then_some(near)
}

/// The place on a line that is nearest to `p`.
pub(super) fn on_line(p: Point, a: Point, b: Point) -> Point {
    let (d, v) = (b - a, p - a);
    if d == Point::ZERO {
        return a;
    }
    let (dx, dy) = (d.x as f64, d.y as f64);
    let along = (v.x as f64 * dx + v.y as f64 * dy) / (dx * dx + dy * dy);
    if along <= 0.0 {
        a
    } else if along >= 1.0 {
        b
    } else {
        Point::new(a.x + (along * dx).round() as Nm, a.y + (along * dy).round() as Nm)
    }
}

/// Which side of the line from `a` to `b` a point is on.
fn side_of(p: Point, a: Point, b: Point) -> i128 {
    let (d, v) = (b - a, p - a);
    (d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128).signum()
}

/// Where two lines cross, if they do so inside both.
pub(super) fn crossing(a: Side, b: Side) -> Option<Point> {
    let (c, d) = (side_of(b.0, a.0, a.1), side_of(b.1, a.0, a.1));
    let (e, f) = (side_of(a.0, b.0, b.1), side_of(a.1, b.0, b.1));
    if c * d >= 0 || e * f >= 0 {
        return None;
    }
    let (r, s, q) = (a.1 - a.0, b.1 - b.0, b.0 - a.0);
    let cross = |u: Point, v: Point| u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64;
    let along = cross(q, s) / cross(r, s);
    let step = |v: Nm| (v as f64 * along).round() as Nm;
    Some(Point::new(a.0.x + step(r.x), a.0.y + step(r.y)))
}

/// The nearer of several ways.
fn nearest(ways: impl IntoIterator<Item = Near>, first: Near) -> Near {
    ways.into_iter()
        .fold(first, |best, way| if way.distance < best.distance { way } else { best })
}

pub(super) fn lines(a: Side, b: Side) -> Near {
    if let Some(at) = crossing(a, b) {
        return Near::new(at, at);
    }
    let first = Near::new(a.0, on_line(a.0, b.0, b.1));
    let others = [
        Near::new(a.1, on_line(a.1, b.0, b.1)),
        Near::new(on_line(b.0, a.0, a.1), b.0),
        Near::new(on_line(b.1, a.0, a.1), b.1),
    ];
    nearest(others, first)
}

/// Whether an arc passes the direction of `angle` as seen from its middle.
fn passes(s: &Sweep, angle: f64) -> bool {
    let turn = std::f64::consts::TAU;
    if s.by >= 0.0 {
        (angle - s.from).rem_euclid(turn) <= s.by
    } else {
        (s.from - angle).rem_euclid(turn) <= -s.by
    }
}

fn at_angle(s: &Sweep, angle: f64) -> Point {
    let (sin, cos) = angle.sin_cos();
    Point::new(
        (s.cx + s.radius * cos).round() as Nm,
        (s.cy + s.radius * sin).round() as Nm,
    )
}

/// The place on an arc that is nearest to `p`.
fn on_arc(p: Point, arc: &Arc3, s: &Sweep) -> Point {
    let angle = (p.y as f64 - s.cy).atan2(p.x as f64 - s.cx);
    if passes(s, angle) {
        at_angle(s, angle)
    } else if p.distance(arc.start) <= p.distance(arc.end) {
        arc.start
    } else {
        arc.end
    }
}

/// The nearest places are at an end, where the two cross, or where the line passes the middle of
/// the arc's circle closest.
fn line_to_arc((a, b): Side, arc: &Arc3, s: &Sweep) -> Near {
    let first = Near::new(a, on_arc(a, arc, s));
    let mut ways = vec![
        Near::new(b, on_arc(b, arc, s)),
        Near::new(on_line(arc.start, a, b), arc.start),
        Near::new(on_line(arc.end, a, b), arc.end),
    ];
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let squared = dx * dx + dy * dy;
    if squared > 0.0 {
        let (ox, oy) = (a.x as f64 - s.cx, a.y as f64 - s.cy);
        let along = -(ox * dx + oy * dy) / squared;
        let passing = (ox + along * dx).hypot(oy + along * dy);
        let half = ((s.radius * s.radius - passing * passing).max(0.0) / squared).sqrt();
        for t in [along, along - half, along + half] {
            if (0.0..=1.0).contains(&t) {
                let at = Point::new(a.x + (t * dx).round() as Nm, a.y + (t * dy).round() as Nm);
                ways.push(Near::new(at, on_arc(at, arc, s)));
            }
        }
    }
    snapped(nearest(ways, first))
}

/// Rounding to whole nanometres can leave crossing things a nanometre apart.
fn snapped(near: Near) -> Near {
    if near.distance > 1.5 {
        return near;
    }
    Near { distance: 0.0, ..near }
}

/// The nearest places are at an end, where the circles cross, or on the line through their middles.
fn arcs((a, s): (&Arc3, &Sweep), (b, t): (&Arc3, &Sweep)) -> Near {
    let first = Near::new(a.start, on_arc(a.start, b, t));
    let mut ways = vec![
        Near::new(a.end, on_arc(a.end, b, t)),
        Near::new(on_arc(b.start, a, s), b.start),
        Near::new(on_arc(b.end, a, s), b.end),
    ];
    let (dx, dy) = (t.cx - s.cx, t.cy - s.cy);
    let (apart, towards) = (dx.hypot(dy), dy.atan2(dx));
    let mut angles = vec![towards, towards + std::f64::consts::PI];
    if apart > 0.0 {
        let cos = (apart * apart + s.radius * s.radius - t.radius * t.radius) / (2.0 * apart * s.radius);
        if cos.abs() <= 1.0 {
            angles.extend([towards + cos.acos(), towards - cos.acos()]);
        }
    }
    for angle in angles.into_iter().filter(|&angle| passes(s, angle)) {
        let at = at_angle(s, angle);
        ways.push(Near::new(at, on_arc(at, b, t)));
    }
    snapped(nearest(ways, first))
}

pub(super) fn arc_bounds(arc: &Arc3, s: &Sweep) -> Rect {
    let quarters = [0.0, 0.5, 1.0, 1.5].map(|q| q * std::f64::consts::PI);
    let reached = quarters.into_iter().filter(|&q| passes(s, q)).map(|q| at_angle(s, q));
    Rect::around([arc.start, arc.end].into_iter().chain(reached))
}

fn start_of(core: &Core) -> Option<Point> {
    match core {
        Core::Point(p) | Core::Line(p, _) => Some(*p),
        Core::Arc(arc, _) => Some(arc.start),
        Core::Area(area) => area.sides().first().map(|s| s.0),
    }
}

/// How far two boxes are apart.
fn box_distance(a: &Rect, b: &Rect) -> f64 {
    let gap = |a0: Nm, a1: Nm, b0: Nm, b1: Nm| (b0 - a1).max(a0 - b1).max(0) as f64;
    gap(a.min.x, a.max.x, b.min.x, b.max.x).hypot(gap(a.min.y, a.max.y, b.min.y, b.max.y))
}

fn area_to_simple(area: &Area, other: &Core, limit: f64) -> Option<Near> {
    let start = start_of(other)?;
    let bounds = Part::new(other.clone(), 0.0).bounds();
    if box_distance(&area.bounds(), &bounds) >= limit {
        return None;
    }
    if area.contains(start) {
        return Some(Near::new(start, start));
    }
    let best = std::cell::Cell::new(None);
    let below = || best.get().map_or(limit, |b: Near| b.distance);
    area.visit(
        |r| box_distance(r, &bounds) < below(),
        |_, &(a, b)| {
            if let Some(near) = cores(&Core::Line(a, b), other, below()) {
                best.set(Some(near));
            }
        },
    );
    best.get()
}

/// Whether all of `part` is inside `outer`.
pub(super) fn encloses(outer: &Area, part: &Part) -> bool {
    let reaches_side = |core: &Core| {
        let bounds = Part::new(core.clone(), 0.0).bounds();
        let limit = part.radius.max(1.0);
        let mut reaches = false;
        outer.visit(
            |r| box_distance(r, &bounds) < limit,
            |_, &(a, b)| reaches |= cores(&Core::Line(a, b), core, limit).is_some(),
        );
        reaches
    };
    let is_clear = match &part.core {
        Core::Area(area) => !area.sides().iter().any(|&(a, b)| reaches_side(&Core::Line(a, b))),
        other => !reaches_side(other),
    };
    is_clear && start_of(&part.core).is_some_and(|p| outer.contains(p))
}

fn areas(a: &Area, b: &Area, limit: f64) -> Option<Near> {
    if box_distance(&a.bounds(), &b.bounds()) >= limit {
        return None;
    }
    // The tree of the larger one saves more.
    if a.sides().len() > b.sides().len() {
        return areas(b, a, limit).map(Near::turned);
    }
    let within = |outer: &Area, inner: &Area| {
        let starts = inner.rings().iter().filter_map(|r| r.first());
        starts.copied().find(|&p| outer.contains(p)).map(|p| Near::new(p, p))
    };
    if let Some(near) = within(b, a).or_else(|| within(a, b)) {
        return Some(near);
    }
    let best = std::cell::Cell::new(None);
    let below = || best.get().map_or(limit, |b: Near| b.distance);
    a.visit(
        |r| box_distance(r, &b.bounds()) < below(),
        |_, &side| {
            let bounds = Rect::around([side.0, side.1]);
            b.visit(
                |r| box_distance(r, &bounds) < below(),
                |_, &other| {
                    let near = lines(side, other);
                    if near.distance < below() {
                        best.set(Some(near));
                    }
                },
            );
        },
    );
    best.get()
}

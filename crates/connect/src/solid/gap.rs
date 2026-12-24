//! Distances between lines and arcs without width.

use std::f64::consts::{PI, TAU};

use ecad_model::{Arc3, Nm, Point, Rect};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Stroke {
    Line(Point, Point),
    Arc(Bow),
}

/// An arc on its circle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bow {
    pub start: Point,
    pub end: Point,
    centre: (f64, f64),
    radius: f64,
    /// The angle halfway along, and how far it reaches to either side of that.
    mid: f64,
    half: f64,
    /// Where it begins, and how far it turns from there.
    from: f64,
    by: f64,
}

impl Bow {
    /// `None` when the arc is a straight line.
    pub fn new(arc: &Arc3) -> Option<Self> {
        let s = arc.sweep()?;
        Some(Self {
            start: arc.start,
            end: arc.end,
            centre: (s.cx, s.cy),
            radius: s.radius,
            mid: s.from + s.by / 2.0,
            half: s.by.abs() / 2.0,
            from: s.from,
            by: s.by,
        })
    }

    fn reaches(&self, x: f64, y: f64) -> bool {
        let angle = (y - self.centre.1).atan2(x - self.centre.0);
        ((angle - self.mid + PI).rem_euclid(TAU) - PI).abs() <= self.half
    }

    /// The place on the circle at an angle.
    fn at(&self, angle: f64) -> (f64, f64) {
        (
            self.centre.0 + self.radius * angle.cos(),
            self.centre.1 + self.radius * angle.sin(),
        )
    }

    fn gap_to_point(&self, x: f64, y: f64) -> f64 {
        if self.reaches(x, y) {
            ((x - self.centre.0).hypot(y - self.centre.1) - self.radius).abs()
        } else {
            [self.start, self.end]
                .map(|e| (x - e.x as f64).hypot(y - e.y as f64))
                .into_iter()
                .fold(f64::MAX, f64::min)
        }
    }

    /// How far along the arc the place nearest to `p` is.
    pub fn along(&self, p: Point) -> f64 {
        if !self.reaches(p.x as f64, p.y as f64) {
            let to_end = p.distance(self.end) < p.distance(self.start);
            return if to_end { self.radius * self.by.abs() } else { 0.0 };
        }
        let angle = (p.y as f64 - self.centre.1).atan2(p.x as f64 - self.centre.0);
        self.radius * ((angle - self.from) * self.by.signum()).rem_euclid(TAU)
    }

    /// The place so far along the arc.
    pub fn place(&self, along: f64) -> Point {
        let (x, y) = self.at(self.from + along / self.radius * self.by.signum());
        Point::new(x.round() as Nm, y.round() as Nm)
    }

    fn gap_to_line(&self, a: Point, b: Point) -> f64 {
        let ends = [
            self.gap_to_point(a.x as f64, a.y as f64),
            self.gap_to_point(b.x as f64, b.y as f64),
            point_gap(self.start, a, b),
            point_gap(self.end, a, b),
        ];
        let nearest = ends.into_iter().fold(f64::MAX, f64::min);
        let (ax, ay) = (a.x as f64 - self.centre.0, a.y as f64 - self.centre.1);
        let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
        let length = dx * dx + dy * dy;
        if length == 0.0 {
            return nearest;
        }
        // The place on the line nearest to the middle of the circle, and where the circle cuts it.
        let foot = -(ax * dx + ay * dy) / length;
        let to_centre = (ax + foot * dx).hypot(ay + foot * dy);
        let place = |t: f64| (a.x as f64 + t * dx, a.y as f64 + t * dy);
        let on_both = |t: f64| (0.0..=1.0).contains(&t) && self.reaches(place(t).0, place(t).1);
        if to_centre < self.radius {
            let cut = ((self.radius * self.radius - to_centre * to_centre) / length).sqrt();
            if on_both(foot - cut) || on_both(foot + cut) {
                return 0.0;
            }
            nearest
        } else if on_both(foot) {
            nearest.min(to_centre - self.radius)
        } else {
            nearest
        }
    }

    fn gap_to_bow(&self, other: &Self) -> f64 {
        let to = |bow: &Self, p: Point| bow.gap_to_point(p.x as f64, p.y as f64);
        let nearest = [
            to(self, other.start),
            to(self, other.end),
            to(other, self.start),
            to(other, self.end),
        ]
        .into_iter()
        .fold(f64::MAX, f64::min);
        let (dx, dy) = (other.centre.0 - self.centre.0, other.centre.1 - self.centre.1);
        let apart = dx.hypot(dy);
        // Arcs about one middle are nearest at an end, wherever they overlap.
        if apart < 1.0 {
            return nearest;
        }
        let towards = dy.atan2(dx);
        let on_both = |(x, y): (f64, f64)| self.reaches(x, y) && other.reaches(x, y);
        let along = (apart * apart + self.radius * self.radius - other.radius * other.radius) / (2.0 * apart);
        if along.abs() <= self.radius {
            let turn = (along / self.radius).acos();
            if on_both(self.at(towards + turn)) || on_both(self.at(towards - turn)) {
                return 0.0;
            }
        }
        // Otherwise they are nearest on the line through both middles, if both get there.
        let sides = [towards, towards + PI];
        sides
            .iter()
            .filter(|&&a| self.reaches(self.at(a).0, self.at(a).1))
            .flat_map(|&a| sides.map(|b| (self.at(a), other.at(b))))
            .filter(|&(_, (x, y))| other.reaches(x, y))
            .map(|((ax, ay), (bx, by))| (ax - bx).hypot(ay - by))
            .fold(nearest, f64::min)
    }
}

impl Stroke {
    /// An arc, or the line that a flat one is.
    pub fn arc(arc: &Arc3) -> Self {
        Bow::new(arc).map_or(Self::Line(arc.start, arc.end), Self::Arc)
    }

    pub fn ends(&self) -> (Point, Point) {
        match self {
            Self::Line(a, b) => (*a, *b),
            Self::Arc(bow) => (bow.start, bow.end),
        }
    }

    pub fn bounds(&self) -> Rect {
        let (a, b) = self.ends();
        let mut out = Rect::around([a, b]);
        if let Self::Arc(bow) = self {
            for quarter in 0..4 {
                let (x, y) = bow.at(quarter as f64 * PI / 2.0);
                if bow.reaches(x, y) {
                    out.add(Point::new(x.round() as Nm, y.round() as Nm));
                }
            }
            // The corners were rounded to whole nanometres.
            out = out.grown(1);
        }
        out
    }

    /// The least distance between the two. Zero only when they meet.
    pub fn gap(self, other: Self) -> f64 {
        match (self, other) {
            (Self::Line(a, b), Self::Line(c, d)) => line_gap(a, b, c, d),
            (Self::Line(a, b), Self::Arc(bow)) | (Self::Arc(bow), Self::Line(a, b)) => bow.gap_to_line(a, b),
            (Self::Arc(a), Self::Arc(b)) => a.gap_to_bow(&b),
        }
    }
}

fn line_gap(a: Point, b: Point, c: Point, d: Point) -> f64 {
    if meet(a, b, c, d) {
        return 0.0;
    }
    [
        point_gap(a, c, d),
        point_gap(b, c, d),
        point_gap(c, a, b),
        point_gap(d, a, b),
    ]
    .into_iter()
    .fold(f64::MAX, f64::min)
}

/// From a point to the nearest place on a line.
fn point_gap(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let (px, py) = ((p.x - a.x) as f64, (p.y - a.y) as f64);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        ((px * dx + py * dy) / length).clamp(0.0, 1.0)
    };
    (px - t * dx).hypot(py - t * dy)
}

pub(crate) fn nearest_on_line(p: Point, a: Point, b: Point) -> Point {
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let length = dx * dx + dy * dy;
    if length == 0.0 {
        return a;
    }
    let t = (((p.x - a.x) as f64 * dx + (p.y - a.y) as f64 * dy) / length).clamp(0.0, 1.0);
    a + Point::new((t * dx).round() as Nm, (t * dy).round() as Nm)
}

/// Whether two lines share a point, without rounding.
pub(crate) fn meet(a: Point, b: Point, c: Point, d: Point) -> bool {
    if !Rect::around([a, b]).intersects(&Rect::around([c, d])) {
        return false;
    }
    let side = |o: Point, p: Point, q: Point| {
        let turn = (p.x - o.x) as i128 * (q.y - o.y) as i128 - (p.y - o.y) as i128 * (q.x - o.x) as i128;
        turn.signum()
    };
    // Boxes that overlap settle the case where all four points lie on one line.
    side(a, b, c) * side(a, b, d) <= 0 && side(c, d, a) * side(c, d, b) <= 0
}

/// The places where two paths come closest, one on each. Where they cross, both are the same.
pub(crate) fn meeting(a: &[Point], b: &[Point]) -> (Point, Point) {
    let pairs = a.windows(2).flat_map(|a| b.windows(2).map(move |b| (a, b)));
    let places = pairs.flat_map(|(a, b)| {
        let (a, b) = ([a[0], a[1]], [b[0], b[1]]);
        let on_b = a.map(|p| (p, nearest_on_line(p, b[0], b[1])));
        let on_a = b.map(|p| (nearest_on_line(p, a[0], a[1]), p));
        let cross = crossing(a, b).map(|p| (p, p));
        on_b.into_iter().chain(on_a).chain(cross)
    });
    places
        .min_by(|(a, b), (c, d)| a.distance(*b).total_cmp(&c.distance(*d)))
        .unwrap_or_default()
}

/// Where two lines cross, unless they are parallel.
fn crossing([a, b]: [Point; 2], [c, d]: [Point; 2]) -> Option<Point> {
    if !meet(a, b, c, d) {
        return None;
    }
    let (u, v, w) = (b - a, d - c, c - a);
    let turn = |p: Point, q: Point| p.x as f64 * q.y as f64 - p.y as f64 * q.x as f64;
    let t = Some(turn(u, v)).filter(|&t| t != 0.0).map(|t| turn(w, v) / t)?;
    Some(a + Point::new((u.x as f64 * t).round() as Nm, (u.y as f64 * t).round() as Nm))
}

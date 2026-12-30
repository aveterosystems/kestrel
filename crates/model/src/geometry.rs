//! Lengths are whole nanometres. Angles are degrees, anticlockwise on screen, with y pointing down.

use std::collections::HashMap;
use std::ops::{Add, Neg, Sub};

/// A length in nanometres.
pub type Nm = i64;
/// One millimetre.
pub const MM: Nm = 1_000_000;

/// The nearest whole nanometre to a length in millimetres.
pub fn mm(v: f64) -> Nm {
    (v * MM as f64).round() as Nm
}

/// A length in millimetres.
pub fn to_mm(v: Nm) -> f64 {
    v as f64 / MM as f64
}

/// A place, or the way from one place to another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Point {
    pub x: Nm,
    pub y: Nm,
}

impl Point {
    /// The origin.
    pub const ZERO: Self = Self { x: 0, y: 0 };

    /// From whole nanometres.
    pub const fn new(x: Nm, y: Nm) -> Self {
        Self { x, y }
    }

    /// From millimetres.
    pub fn mm(x: f64, y: f64) -> Self {
        Self::new(mm(x), mm(y))
    }

    /// How far it is to another point, in nanometres.
    pub fn distance(self, other: Self) -> f64 {
        let d = self - other;
        (d.x as f64).hypot(d.y as f64)
    }

    /// Turned about the origin. Quarter turns are exact.
    pub fn rotated(self, degrees: f64) -> Self {
        let turn = degrees.rem_euclid(360.0);
        if turn == 0.0 {
            self
        } else if turn == 90.0 {
            Self::new(self.y, -self.x)
        } else if turn == 180.0 {
            -self
        } else if turn == 270.0 {
            Self::new(-self.y, self.x)
        } else {
            let (s, c) = turn.to_radians().sin_cos();
            let (x, y) = (self.x as f64, self.y as f64);
            Self::new((x * c + y * s).round() as Nm, (y * c - x * s).round() as Nm)
        }
    }
}

impl Add for Point {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Point {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl Neg for Point {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

/// Where a footprint or symbol sits. Its own parts are stored relative to this.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placement {
    pub at: Point,
    pub angle: f64,
}

impl Placement {
    /// From its own coordinates to those of the board or sheet.
    pub fn apply(&self, local: Point) -> Point {
        local.rotated(self.angle) + self.at
    }
}

/// An upright box. `EMPTY` holds nothing and grows from the first point added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    /// Holds nothing.
    pub const EMPTY: Self = Self {
        min: Point::new(Nm::MAX, Nm::MAX),
        max: Point::new(Nm::MIN, Nm::MIN),
    };

    /// The smallest box around some points.
    pub fn around(points: impl IntoIterator<Item = Point>) -> Self {
        points.into_iter().fold(Self::EMPTY, |mut r, p| {
            r.add(p);
            r
        })
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y
    }

    /// Grows to hold a point.
    pub fn add(&mut self, p: Point) {
        self.min = Point::new(self.min.x.min(p.x), self.min.y.min(p.y));
        self.max = Point::new(self.max.x.max(p.x), self.max.y.max(p.y));
    }

    /// The smallest box around both.
    pub fn union(self, o: Self) -> Self {
        Self {
            min: Point::new(self.min.x.min(o.min.x), self.min.y.min(o.min.y)),
            max: Point::new(self.max.x.max(o.max.x), self.max.y.max(o.max.y)),
        }
    }

    /// Larger by `by` on every side, however much that is. An empty box stays empty.
    pub fn grown(self, by: Nm) -> Self {
        if self.is_empty() {
            return self;
        }
        Self {
            min: Point::new(self.min.x.saturating_sub(by), self.min.y.saturating_sub(by)),
            max: Point::new(self.max.x.saturating_add(by), self.max.y.saturating_add(by)),
        }
    }

    /// Whether the point is in it or on its edge.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    /// Whether the two share a point.
    pub fn intersects(&self, o: &Self) -> bool {
        self.min.x <= o.max.x && o.min.x <= self.max.x && self.min.y <= o.max.y && o.min.y <= self.max.y
    }
}

/// An arc through three points. They stay as given, so nothing drifts when a file is saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arc3 {
    pub start: Point,
    pub mid: Point,
    pub end: Point,
}

/// The circle an [`Arc3`] lies on. Angles are in radians with y pointing down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub cx: f64,
    pub cy: f64,
    pub radius: f64,
    pub from: f64,
    /// Signed: positive goes from +x towards +y.
    pub by: f64,
}

impl Arc3 {
    /// `None` when the three points lie on a line, which is then what the arc is.
    pub fn sweep(&self) -> Option<Sweep> {
        // Relative to the start, so large coordinates do not cost precision.
        let (m, e) = (self.mid - self.start, self.end - self.start);
        let (mx, my, ex, ey) = (m.x as f64, m.y as f64, e.x as f64, e.y as f64);
        let (cx, cy, whole) = if self.start == self.end {
            // A full circle: the middle point is opposite the start.
            (mx / 2.0, my / 2.0, self.mid != self.start)
        } else {
            let d = 2.0 * (mx * ey - my * ex);
            if d.abs() < 1.0 {
                return None;
            }
            let (m2, e2) = (mx * mx + my * my, ex * ex + ey * ey);
            ((ey * m2 - my * e2) / d, (mx * e2 - ex * m2) / d, false)
        };
        let radius = cx.hypot(cy);
        if radius == 0.0 {
            return None;
        }
        let turn = std::f64::consts::TAU;
        let from = (-cy).atan2(-cx);
        let by = if whole {
            turn
        } else {
            let to_mid = ((my - cy).atan2(mx - cx) - from).rem_euclid(turn);
            let to_end = ((ey - cy).atan2(ex - cx) - from).rem_euclid(turn);
            if to_mid <= to_end { to_end } else { to_end - turn }
        };
        Some(Sweep {
            cx: self.start.x as f64 + cx,
            cy: self.start.y as f64 + cy,
            radius,
            from,
            by,
        })
    }

    /// Points along the arc, both ends included, never further than `tolerance` from it.
    pub fn flatten(&self, tolerance: Nm) -> Vec<Point> {
        let Some(s) = self.sweep() else {
            return vec![self.start, self.mid, self.end];
        };
        let step = 2.0 * (1.0 - (tolerance.max(1) as f64 / s.radius).min(1.0)).acos();
        let n = (s.by.abs() / step.max(1e-4)).ceil().max(2.0) as usize;
        let mut out = Vec::with_capacity(n + 1);
        out.push(self.start);
        for i in 1..n {
            let a = s.from + s.by * i as f64 / n as f64;
            out.push(Point::new(
                (s.cx + s.radius * a.cos()).round() as Nm,
                (s.cy + s.radius * a.sin()).round() as Nm,
            ));
        }
        out.push(self.end);
        out
    }

    /// Along the arc, in nanometres.
    pub fn length(&self) -> f64 {
        self.sweep().map_or_else(
            || self.start.distance(self.mid) + self.mid.distance(self.end),
            |s| s.radius * s.by.abs(),
        )
    }
}

/// Which of these lines an outline does without: those no longer than `reach`, and those that lie on an earlier one
/// from end to end, whichever way round. Imported outlines have both, and then no way along all of their lines closes.
// shortcut: a line that lies only on a part of another isn't found, split both where they meet when a file needs it
pub fn needless<'a>(lines: impl IntoIterator<Item = &'a [Point]>, reach: Nm) -> Vec<bool> {
    let cell = |p: Point| (p.x.div_euclid(reach), p.y.div_euclid(reach));
    let mut earlier: HashMap<(Nm, Nm), Vec<[Point; 3]>> = HashMap::new();
    let mut is_needless = |line: &[Point]| {
        let (Some(&start), Some(&end)) = (line.first(), line.last()) else {
            return false;
        };
        let (a, b) = (line[(line.len() - 1) / 2], line[line.len() / 2]);
        let middle = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
        let near = |a: Point, b: Point| a.distance(b) <= reach as f64;
        if near(start, end) && near(start, middle) {
            return true;
        }
        let is_on = |&[from, to, half]: &[Point; 3]| {
            near(middle, half) && (near(start, from) && near(end, to) || near(start, to) && near(end, from))
        };
        let (x, y) = cell(middle);
        let mut around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)));
        let found = around.any(|at| earlier.get(&at).is_some_and(|there| there.iter().any(is_on)));
        if !found {
            earlier.entry((x, y)).or_default().push([start, end, middle]);
        }
        found
    };
    lines.into_iter().map(&mut is_needless).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_turns_are_exact_and_agree_with_the_general_case() {
        let p = Point::new(3, 1);
        assert_eq!(p.rotated(90.0), Point::new(1, -3));
        assert_eq!(p.rotated(-90.0), p.rotated(270.0));
        let big = Point::mm(12.5, -7.25);
        assert!(big.rotated(90.0).distance(big.rotated(90.000_000_001)) < 2.0);
        assert!(big.rotated(180.0).distance(big.rotated(180.000_000_001)) < 2.0);
    }

    #[test]
    fn a_box_grown_without_limit_holds_everything() {
        let around = Rect::around([Point::mm(-1.0, -2.0), Point::mm(3.0, 4.0)]);
        assert!(around.grown(Nm::MAX).contains(Point::mm(-900.0, 900.0)));
        assert_eq!(Rect::EMPTY.grown(Nm::MAX), Rect::EMPTY);
    }

    #[test]
    fn arcs_bend_the_way_their_middle_says() {
        let r = MM;
        let short = Arc3 {
            start: Point::new(r, 0),
            mid: Point::mm(0.5f64.sqrt(), 0.5f64.sqrt()),
            end: Point::new(0, r),
        };
        let long = Arc3 {
            mid: Point::mm(-(0.5f64.sqrt()), -(0.5f64.sqrt())),
            ..short
        };
        assert!((short.length() - r as f64 * std::f64::consts::FRAC_PI_2).abs() < 2.0);
        assert!((long.length() - r as f64 * 3.0 * std::f64::consts::FRAC_PI_2).abs() < 2.0);
        let line = Arc3 {
            start: Point::ZERO,
            mid: Point::new(5, 5),
            end: Point::new(10, 10),
        };
        assert_eq!(line.sweep(), None);
        let circle = Arc3 {
            start: Point::new(r, 0),
            mid: Point::new(-r, 0),
            end: Point::new(r, 0),
        };
        assert!((circle.length() - r as f64 * std::f64::consts::TAU).abs() < 1.0);
    }

    #[test]
    fn flattened_arcs_stay_within_tolerance() {
        let c = Point::mm(150.0, 100.0);
        let a = Arc3 {
            start: c + Point::mm(10.0, 0.0),
            mid: c + Point::mm(0.0, -10.0),
            end: c + Point::mm(-10.0, 0.0),
        };
        let pts = a.flatten(1000);
        for w in pts.windows(2) {
            let mid = Point::new((w[0].x + w[1].x) / 2, (w[0].y + w[1].y) / 2);
            assert!((mid.distance(c) - 10.0 * MM as f64).abs() <= 1001.0);
        }
        assert!(pts.len() < 200);
    }

    #[test]
    fn a_line_on_another_and_a_tiny_one_are_needless() {
        let p = Point::mm;
        let lines = [
            vec![p(0.0, 0.0), p(10.0, 0.0)],
            vec![p(10.0, 0.0), p(0.0, 0.000_01)],
            // The same ends over a curve, and a line beside the first.
            vec![p(0.0, 0.0), p(5.0, 2.0), p(10.0, 0.0)],
            vec![p(0.0, 0.1), p(10.0, 0.1)],
            vec![p(10.0, 0.0), p(10.0, 0.000_01)],
        ];
        assert_eq!(
            needless(lines.iter().map(|line| &**line), 10_000),
            [false, true, false, false, true]
        );
    }
}

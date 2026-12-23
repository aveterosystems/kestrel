//! Curves, and the edges of faces as points along them.

use std::f64::consts::TAU;

use glam::{DVec2, DVec3, DVec4};

use crate::parse::{File, Value};

/// The most corners a full turn gets, and the fewest.
const TURN: (f64, f64) = (8.0, 96.0);
/// Higher curves than this are not in any file seen, and would not fit the room set aside for them.
const DEGREE: usize = 15;

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub at: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
}

impl Frame {
    pub fn new(at: DVec3, z: DVec3, x: Option<DVec3>) -> Self {
        let z = z.try_normalize().unwrap_or(DVec3::Z);
        let flat = |v: DVec3| (v - z * v.dot(z)).try_normalize();
        let x = x.and_then(flat).unwrap_or_else(|| z.any_orthonormal_vector());
        Self {
            at,
            x,
            y: z.cross(x),
            z,
        }
    }

    pub fn local(&self, p: DVec3) -> DVec3 {
        let d = p - self.at;
        DVec3::new(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }

    pub fn out(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.at + self.x * x + self.y * y + self.z * z
    }
}

/// The angle between corners so that a chord strays no more than `tolerance` from a circle.
pub fn step(radius: f64, tolerance: f64) -> f64 {
    let a = 2.0 * (1.0 - (tolerance / radius.max(1e-12)).min(1.0)).acos();
    a.clamp(TAU / TURN.1, TAU / TURN.0)
}

/// Knots of a spline, each written out as often as it counts.
#[derive(Clone, Debug)]
pub struct Knots {
    pub degree: usize,
    pub at: Vec<f64>,
    /// How many control points go with them.
    pub count: usize,
}

impl Knots {
    pub fn new(degree: Option<f64>, count: usize, often: &Value, at: &Value) -> Option<Self> {
        let mut all: Vec<f64> = vec![];
        for (n, k) in often.list().iter().zip(at.list()) {
            let n = n.number().filter(|n| (1.0..=(DEGREE + 1) as f64).contains(n))?;
            all.extend(std::iter::repeat_n(k.number()?, n as usize));
        }
        Self::sound(degree, count, all)
    }

    fn sound(degree: Option<f64>, count: usize, all: Vec<f64>) -> Option<Self> {
        let degree = degree.filter(|d| (1.0..=DEGREE as f64).contains(d))? as usize;
        let ordered = all.windows(2).all(|w| w[0] <= w[1]);
        (ordered && count > degree && all.len() == count + degree + 1).then_some(Self { degree, at: all, count })
    }

    pub fn range(&self) -> (f64, f64) {
        (self.at[self.degree], self.at[self.count])
    }

    /// Places where the curve may bend sharply, both ends included.
    pub fn spans(&self) -> Vec<f64> {
        let mut out = self.at[self.degree..=self.count].to_vec();
        out.dedup();
        out
    }

    /// The first control point that counts at `t`, and how much each counts, with how fast that changes.
    pub fn weigh(&self, t: f64) -> (usize, [[f64; DEGREE + 1]; 2]) {
        let p = self.degree;
        let (lo, hi) = self.range();
        // A closed one may be asked for a place a whole turn further on.
        let t = if t < lo - 1e-9 * (hi - lo) || t > hi + 1e-9 * (hi - lo) {
            lo + (t - lo).rem_euclid(hi - lo)
        } else {
            t
        };
        let t = t.clamp(lo, hi);
        let span = self.at[p..self.count].partition_point(|k| *k <= t).max(1) + p - 1;
        let mut n = [0.0; DEGREE + 1];
        let mut slope = [0.0; DEGREE + 1];
        n[0] = 1.0;
        for d in 1..=p {
            let before = n;
            let mut saved = 0.0;
            for r in 0..d {
                let (right, left) = (self.at[span + r + 1], self.at[span + 1 + r - d]);
                let share = if right > left { before[r] / (right - left) } else { 0.0 };
                n[r] = saved + (right - t) * share;
                saved = (t - left) * share;
                if d == p {
                    slope[r] -= d as f64 * share;
                    slope[r + 1] += d as f64 * share;
                }
            }
            n[d] = saved;
        }
        (span - p, [n, slope])
    }
}

/// How far apart the knots of a spline are.
pub enum Spacing<'a> {
    /// Written in the file: how often each counts, then where they are.
    Given(Vec<Value<'a>>),
    /// All one apart, with both ends counted as often as makes the spline start and end on its outer points.
    Quasi,
    Even,
    /// Pieces that each have points of their own.
    Bezier,
}

impl Spacing<'_> {
    /// `often` and `at` are places in what the file gives.
    pub fn knots(&self, degree: Option<f64>, count: usize, often: usize, at: usize) -> Option<Knots> {
        let p = degree.filter(|d| (1.0..=DEGREE as f64).contains(d))? as usize;
        let inner = count.checked_sub(p + 1)?;
        let all: Vec<f64> = match self {
            Self::Given(v) => return Knots::new(degree, count, v.get(often)?, v.get(at)?),
            Self::Quasi => (0..count + p + 1)
                .map(|i| i.saturating_sub(p).min(inner + 1) as f64)
                .collect(),
            Self::Even => (0..count + p + 1).map(|i| i as f64 - p as f64).collect(),
            Self::Bezier => (0..count + p + 1)
                .map(|i| (i.saturating_sub(1) / p).min((count - 1) / p) as f64)
                .collect(),
        };
        Knots::sound(degree, count, all)
    }
}

#[derive(Clone, Debug)]
pub enum Curve {
    Line(DVec3, DVec3),
    /// A circle when both radii are the same.
    Ellipse(Frame, f64, f64),
    /// Control points times their weight, with the weight last.
    Spline(Knots, Vec<DVec4>),
}

/// How a spline's point and slope come from weighed control points.
pub fn divide(p: DVec4, d: DVec4) -> (DVec3, DVec3) {
    let at = p.truncate() / p.w;
    (at, (d.truncate() - at * d.w) / p.w)
}

pub fn weighted(points: &[DVec3], weights: Option<&Value>) -> Option<Vec<DVec4>> {
    let Some(w) = weights else {
        return Some(points.iter().map(|p| p.extend(1.0)).collect());
    };
    let w: Vec<f64> = w
        .list()
        .iter()
        .flat_map(|w| {
            if w.list().is_empty() {
                std::slice::from_ref(w)
            } else {
                w.list()
            }
        })
        .filter_map(Value::number)
        .collect();
    let fine = w.len() == points.len() && w.iter().all(|w| *w > 0.0);
    fine.then(|| points.iter().zip(w).map(|(p, w)| (*p * w).extend(w)).collect())
}

impl File<'_> {
    fn three(&self, id: u32, name: &str) -> Option<DVec3> {
        let v = self.get(id, name)?;
        let v = v.iter().find(|v| !v.list().is_empty())?.list();
        let n = |i: usize| v.get(i).and_then(Value::number);
        Some(DVec3::new(n(0)?, n(1)?, n(2).unwrap_or(0.0)))
    }

    pub fn point(&self, id: u32) -> Option<DVec3> {
        self.three(id, "CARTESIAN_POINT")
    }

    pub fn direction(&self, id: u32) -> Option<DVec3> {
        self.three(id, "DIRECTION")
    }

    pub fn frame(&self, id: u32) -> Option<Frame> {
        let v = self.any(id);
        let dir = |i: usize| v.get(i).and_then(Value::id).and_then(|d| self.direction(d));
        Some(Frame::new(
            self.point(v.get(1)?.id()?)?,
            dir(2).unwrap_or(DVec3::Z),
            dir(3),
        ))
    }

    /// A spline whose knots go without saying: degrees and points, and how the knots lie. `kind` is CURVE or SURFACE.
    pub fn plain_spline(&self, id: u32, kind: &str) -> Option<(Vec<Value<'_>>, Spacing<'_>)> {
        let kinds = [
            ("QUASI_UNIFORM", Spacing::Quasi),
            ("UNIFORM", Spacing::Even),
            ("BEZIER", Spacing::Bezier),
        ];
        let (v, spacing) = kinds
            .into_iter()
            .find_map(|(n, s)| Some((self.get(id, &format!("{n}_{kind}"))?, s)))?;
        let shape = if v.len() > 2 {
            v[1..].to_vec()
        } else {
            self.get(id, &format!("B_SPLINE_{kind}"))?
        };
        Some((shape, spacing))
    }

    pub fn curve(&self, id: u32) -> Option<Curve> {
        self.curve_in(id, 0)
    }

    fn curve_in(&self, id: u32, depth: usize) -> Option<Curve> {
        let v = self.any(id);
        let n = |i: usize| v.get(i).and_then(Value::number);
        let to = |i: usize| v.get(i).and_then(Value::id);
        Some(match self.name(id) {
            "LINE" => {
                let vector = self.get(to(2)?, "VECTOR")?;
                Curve::Line(
                    self.point(to(1)?)?,
                    self.direction(vector.get(1)?.id()?)?.try_normalize()?,
                )
            }
            "CIRCLE" => Curve::Ellipse(self.frame(to(1)?)?, n(2)?, n(2)?),
            "ELLIPSE" => Curve::Ellipse(self.frame(to(1)?)?, n(2)?, n(3)?),
            "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" | "TRIMMED_CURVE" if depth < 8 => {
                self.curve_in(to(1)?, depth + 1)?
            }
            "POLYLINE" => {
                let points: Option<Vec<_>> = v.get(1)?.ids().map(|p| self.point(p)).collect();
                let points = points.filter(|p| p.len() > 1)?;
                let n = points.len();
                let at = [0].into_iter().chain(0..n).chain([n - 1]).map(|i| i as f64).collect();
                Curve::Spline(
                    Knots {
                        degree: 1,
                        at,
                        count: n,
                    },
                    weighted(&points, None)?,
                )
            }
            _ => {
                // Written as one record, or as several with the name left to the first of them.
                let (shape, spacing) = if let Some(plain) = self.plain_spline(id, "CURVE") {
                    plain
                } else {
                    let v = self.get(id, "B_SPLINE_CURVE_WITH_KNOTS")?;
                    if v.len() > 7 {
                        (v[1..3].to_vec(), Spacing::Given(v[6..8].to_vec()))
                    } else {
                        (self.get(id, "B_SPLINE_CURVE")?, Spacing::Given(v))
                    }
                };
                let points: Option<Vec<_>> = shape.get(1)?.ids().map(|p| self.point(p)).collect();
                let points = points?;
                let knots = spacing.knots(shape.first()?.number(), points.len(), 0, 1)?;
                let weights = self.get(id, "RATIONAL_B_SPLINE_CURVE");
                Curve::Spline(knots, weighted(&points, weights.as_ref().and_then(|w| w.first()))?)
            }
        })
    }
}

impl Curve {
    pub fn at(&self, t: f64) -> DVec3 {
        self.both(t).0
    }

    /// The point and the slope.
    pub fn both(&self, t: f64) -> (DVec3, DVec3) {
        match self {
            Self::Line(at, dir) => (*at + *dir * t, *dir),
            Self::Ellipse(f, a, b) => {
                let (s, c) = t.sin_cos();
                (f.out(a * c, b * s, 0.0), f.y * (b * c) - f.x * (a * s))
            }
            Self::Spline(knots, points) => {
                let (first, [n, slope]) = knots.weigh(t);
                let sum = |by: &[f64]| {
                    let near = &points[first..=first + knots.degree];
                    near.iter().zip(by).fold(DVec4::ZERO, |s, (p, w)| s + *p * *w)
                };
                divide(sum(&n), sum(&slope))
            }
        }
    }

    /// Where the parameter starts and ends. A line has no ends.
    pub fn range(&self) -> Option<(f64, f64)> {
        match self {
            Self::Line(..) => None,
            Self::Ellipse(..) => Some((0.0, TAU)),
            Self::Spline(k, _) => Some(k.range()),
        }
    }

    /// Whether it comes back to where it started.
    pub fn closed(&self) -> bool {
        match self {
            Self::Line(..) => false,
            Self::Ellipse(..) => true,
            Self::Spline(k, _) => {
                let (lo, hi) = k.range();
                self.at(lo).distance(self.at(hi)) < 1e-6
            }
        }
    }

    /// The parameter where `miss` is smallest, for a function that gets a point and gives how far off it is.
    /// When several are as good it is the one downhill from `near`. A line starts from `start`.
    pub fn nearest(&self, near: Option<f64>, start: f64, miss: impl Fn(DVec3) -> f64) -> f64 {
        let f = |t: f64| miss(self.at(t));
        let Some((lo, hi)) = self.range() else {
            return downhill(&f, near.unwrap_or(start), 1e-3, (f64::MIN, f64::MAX));
        };
        // A circle goes on past its start, but a spline has nothing there.
        let ends = if matches!(self, Self::Spline(..)) {
            (lo, hi)
        } else {
            (f64::MIN, f64::MAX)
        };
        let whole = hi - lo;
        if let Some(near) = near {
            let t = downhill(&f, near.clamp(ends.0, ends.1), whole * 1e-4, ends);
            if f(t) < 1e-6 {
                return t;
            }
        }
        let n = match self {
            Self::Spline(k, _) => (k.count * 4).clamp(24, 400),
            _ => 24,
        };
        let at = |i: usize| lo + whole * i as f64 / n as f64;
        let mut order: Vec<(f64, usize)> = (0..=n).map(|i| (f(at(i)), i)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let best = |&(_, i): &(f64, usize)| lowest(&f, at(i.saturating_sub(1)), at((i + 1).min(n)));
        // Two places can look equally near until they are searched.
        let all = order.iter().take(3).map(best);
        all.min_by(|a, b| f(*a).total_cmp(&f(*b))).unwrap_or(lo)
    }

    /// Points along the part from `a` to `b`. A turn is as fine as its size asks for.
    pub fn points(&self, a: f64, b: f64, tolerance: f64) -> Vec<f64> {
        let even = |n: usize| (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect::<Vec<_>>();
        match self {
            Self::Line(..) => vec![a, b],
            Self::Ellipse(_, x, y) => {
                even(((b - a).abs() / step(x.max(*y), tolerance) - 1e-6).ceil().max(1.0) as usize)
            }
            Self::Spline(k, _) => {
                let (lo, hi) = (a.min(b), a.max(b));
                let mut at = vec![lo];
                at.extend(
                    k.spans()
                        .into_iter()
                        .filter(|t| *t > lo + 1e-9 * (hi - lo) && *t < hi - 1e-9 * (hi - lo)),
                );
                at.push(hi);
                let mut out = vec![lo];
                for w in at.windows(2) {
                    self.split(w[0], w[1], tolerance, if k.degree == 1 { 0 } else { 6 }, &mut out);
                }
                if a > b {
                    out.reverse();
                }
                out
            }
        }
    }

    fn split(&self, a: f64, b: f64, tolerance: f64, depth: usize, out: &mut Vec<f64>) {
        let (p, q) = (self.at(a), self.at(b));
        let stray = |t: f64| {
            let (d, r) = (q - p, self.at(a + (b - a) * t) - p);
            (r - d * (r.dot(d) / d.length_squared().max(1e-30)).clamp(0.0, 1.0)).length()
        };
        if depth > 0 && [0.25, 0.5, 0.75].into_iter().any(|t| stray(t) > tolerance) {
            let mid = (a + b) / 2.0;
            self.split(a, mid, tolerance, depth - 1, out);
            self.split(mid, b, tolerance, depth - 1, out);
        } else {
            out.push(b);
        }
    }
}

/// Goes down from `at` to the first low place, in steps that grow from `wide`.
fn downhill(f: &impl Fn(f64) -> f64, mut at: f64, mut wide: f64, ends: (f64, f64)) -> f64 {
    let mut here = f(at);
    for _ in 0..80 {
        let (a, b) = ((at - wide).max(ends.0), (at + wide).min(ends.1));
        let (fa, fb) = (f(a), f(b));
        if fa >= here && fb >= here {
            return lowest(f, a, b);
        }
        (at, here) = if fa < fb { (a, fa) } else { (b, fb) };
        wide *= 2.0;
    }
    at
}

/// The lowest place of `f` between two others, by the golden section.
fn lowest(f: &impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    const G: f64 = 0.618_033_988_749_894_9;
    let (mut c, mut d) = (b - G * (b - a), a + G * (b - a));
    let (mut fc, mut fd) = (f(c), f(d));
    for _ in 0..56 {
        if fc < fd {
            (b, d, fd) = (d, c, fc);
            c = b - G * (b - a);
            fc = f(c);
        } else {
            (a, c, fc) = (c, d, fd);
            d = a + G * (b - a);
            fd = f(d);
        }
    }
    (a + b) / 2.0
}

/// The angle of a place in a plane, or `None` in the very middle.
pub fn angle(p: DVec2) -> Option<f64> {
    (p.length() > 1e-7).then(|| p.y.atan2(p.x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knots_that_go_without_saying() {
        let at = |s: Spacing, degree: f64, count| s.knots(Some(degree), count, 0, 0).map(|k| k.at);
        assert_eq!(
            at(Spacing::Quasi, 2.0, 5).unwrap(),
            [0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0]
        );
        assert_eq!(
            at(Spacing::Bezier, 2.0, 5).unwrap(),
            [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0]
        );
        assert_eq!(at(Spacing::Even, 1.0, 3).unwrap(), [-1.0, 0.0, 1.0, 2.0, 3.0]);
        assert_eq!(at(Spacing::Quasi, 3.0, 3), None);
    }
}

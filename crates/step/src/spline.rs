//! What spline curves and surfaces have in common: knots, and weighed control points.

use glam::{DVec3, DVec4};

use crate::file::{File, Value};

/// Higher curves than this are not in any file seen, and would not fit the room set aside for them.
const DEGREE: usize = 15;

/// Knots of a spline, each written out as often as it counts.
#[derive(Clone, Debug)]
pub struct Knots {
    pub degree: usize,
    pub at: Vec<f64>,
    /// How many control points go with them.
    pub count: usize,
}

impl Knots {
    /// From how often each knot counts, and where it is.
    pub fn new(degree: Option<f64>, count: usize, often: &Value, at: &Value) -> Option<Self> {
        let mut all: Vec<f64> = vec![];
        for (n, k) in often.list().iter().zip(at.list()) {
            let n = n.number().filter(|n| (1.0..=(DEGREE + 1) as f64).contains(n))?;
            all.extend(std::iter::repeat_n(k.number()?, n as usize));
        }
        Self::sound(degree, count, all)
    }

    /// Only if the numbers go together.
    fn sound(degree: Option<f64>, count: usize, all: Vec<f64>) -> Option<Self> {
        let degree = degree.filter(|d| (1.0..=DEGREE as f64).contains(d))? as usize;
        let ordered = all.windows(2).all(|w| w[0] <= w[1]);
        (ordered && count > degree && all.len() == count + degree + 1).then_some(Self { degree, at: all, count })
    }

    /// Where the parameter starts and ends.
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

/// How a spline's point and slope come from weighed control points.
pub fn divide(p: DVec4, d: DVec4) -> (DVec3, DVec3) {
    let at = p.truncate() / p.w;
    (at, (d.truncate() - at * d.w) / p.w)
}

/// Control points times their weight. `None` when the weights do not go with them.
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

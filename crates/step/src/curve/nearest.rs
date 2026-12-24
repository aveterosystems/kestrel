//! The place on a curve that is nearest to something.

use glam::DVec3;

use super::Curve;

impl Curve {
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

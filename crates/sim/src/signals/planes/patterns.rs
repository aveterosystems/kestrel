//! The shapes that a field can have across the opening of a coaxial line.

use std::f64::consts::PI;

use super::Number;
use super::bessel::Standing;

/// How much is kept of what is without end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Size {
    /// TE patterns go up to this order, or there are none at 0.
    pub te: i32,
    /// TM patterns go up to this order, or there are none at −1.
    pub tm: i32,
    /// Of each order.
    pub count: usize,
    /// Whether even waves that hardly matter are followed round the ground vias.
    pub every_wave: bool,
}

impl Size {
    /// Within 0.0002 of far more patterns in any S-parameter at 10 GHz.
    pub const USED: Self = Self {
        te: 2,
        tm: 1,
        count: 2,
        every_wave: false,
    };
    /// The ordinary pattern and no other.
    pub const PLAIN: Self = Self {
        te: 0,
        tm: -1,
        count: 0,
        every_wave: false,
    };
    /// The ordinary pattern and the one that fades the least after it.
    pub const FIRST: Self = Self {
        te: 1,
        count: 1,
        ..Self::PLAIN
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The ordinary one, which a line carries at any frequency.
    Tem,
    Te,
    Tm,
}

pub struct Pattern {
    pub kind: Kind,
    /// Turns of its phase around the barrel.
    pub order: i32,
    pub cutoff: f64,
    /// What it drives between the planes: at each of the points across the opening and then at its
    /// edge. The electric waves first, then the magnetic ones.
    pub rings: [Vec<Number>; 2],
    pub norm: f64,
}

pub struct Patterns {
    pub size: Size,
    /// Radii across the opening, and its edge as the last.
    pub points: Vec<f64>,
    /// The first is the ordinary one.
    pub list: Vec<Pattern>,
}

/// Points and weights for sums over −1 to 1.
const POINTS: usize = 24;

struct Across {
    barrel: f64,
    opening: f64,
    points: Vec<f64>,
    /// Each with its own radius in it.
    weights: Vec<f64>,
}

impl Patterns {
    /// `None` if there is no room between the barrel and the edge of its opening.
    pub fn new(barrel: f64, opening: f64, size: Size) -> Option<Self> {
        if !(barrel > 0.0 && opening > barrel && opening.is_finite()) {
            return None;
        }
        let across = match size.te > 0 || size.tm >= 0 {
            true => Across::new(barrel, opening),
            // The ordinary pattern only has a source at the edge.
            false => Across::empty(barrel, opening),
        };
        let mut list = vec![Pattern {
            kind: Kind::Tem,
            order: 0,
            cutoff: 0.0,
            rings: [across.ring(None, Number::ONE), across.ring(None, Number::ZERO)],
            norm: 2.0 * PI * (opening / barrel).ln(),
        }];
        for (kind, orders) in [(Kind::Te, 1..=size.te), (Kind::Tm, 0..=size.tm)] {
            for order in orders {
                for cutoff in across.cutoffs(kind, order, size.count) {
                    list.push(across.pattern(kind, order, cutoff));
                    if order > 0 {
                        list.push(across.pattern(kind, -order, cutoff));
                    }
                }
            }
        }
        let mut points = across.points;
        points.push(opening);
        Some(Self { size, points, list })
    }

    /// The radius of the opening.
    pub fn opening(&self) -> f64 {
        self.points.last().copied().unwrap_or(0.0)
    }

    /// The highest order among them.
    pub fn order(&self) -> i32 {
        self.list.iter().map(|p| p.order.abs()).max().unwrap_or(0)
    }
}

impl Across {
    fn empty(barrel: f64, opening: f64) -> Self {
        Self {
            barrel,
            opening,
            points: Vec::new(),
            weights: Vec::new(),
        }
    }

    fn new(barrel: f64, opening: f64) -> Self {
        let (middle, half) = ((opening + barrel) / 2.0, (opening - barrel) / 2.0);
        let (places, weights) = legendre(POINTS);
        let points: Vec<f64> = places.iter().map(|x| middle + half * x).collect();
        let weights = weights.iter().zip(&points).map(|(w, r)| half * w * r).collect();
        Self {
            barrel,
            opening,
            points,
            weights,
        }
    }

    /// The source at each point, if any, and the one at the edge.
    fn ring(&self, inside: Option<(f64, &[f64])>, edge: Number) -> Vec<Number> {
        let mut out = vec![Number::ZERO; self.points.len()];
        if let Some((scale, shape)) = inside {
            let sources = shape.iter().zip(&self.weights).map(|(s, w)| (scale * s * w).into());
            out = sources.collect();
        }
        out.push(edge);
        out
    }

    /// The first frequencies, as wave numbers, that fit between barrel and edge. For TE patterns the
    /// slope is zero on both, and for TM ones the field itself.
    fn cutoffs(&self, kind: Kind, order: i32, count: usize) -> Vec<f64> {
        const STEPS: usize = 4000;
        let misfit = |g: f64| {
            let (a, b) = (
                Standing::new(order, g * self.barrel),
                Standing::new(order, g * self.opening),
            );
            match kind {
                Kind::Te => b.j_slope * a.y_slope - a.j_slope * b.y_slope,
                _ => b.j * a.y - a.j * b.y,
            }
        };
        let (from, to) = (
            1e-3 / self.opening,
            (count + 3) as f64 * PI / (self.opening - self.barrel),
        );
        let at = |i: usize| from + (to - from) * i as f64 / STEPS as f64;
        let mut out = Vec::with_capacity(count);
        let mut before = misfit(at(0));
        for i in 1..=STEPS {
            let now = misfit(at(i));
            if before * now < 0.0 {
                out.push(root(misfit, at(i - 1), at(i)));
                if out.len() == count {
                    break;
                }
            }
            before = now;
        }
        out
    }

    fn pattern(&self, kind: Kind, order: i32, cutoff: f64) -> Pattern {
        let (g, m) = (cutoff, order.abs());
        let inner = Standing::new(m, g * self.barrel);
        let shape = |r: f64| {
            let here = Standing::new(m, g * r);
            match kind {
                Kind::Te => here.j * inner.y_slope - inner.j_slope * here.y,
                _ => here.j * inner.y - inner.j * here.y,
            }
        };
        let values: Vec<f64> = self.points.iter().map(|&r| shape(r)).collect();
        let sum: f64 = values.iter().zip(&self.weights).map(|(s, w)| w * s * s).sum();
        // How strongly the field points outwards at the edge, times the edge's radius.
        let edge = if kind == Kind::Te {
            Number::new(0.0, -f64::from(order) * shape(self.opening))
        } else {
            let outer = Standing::new(m, g * self.opening);
            (g * (outer.j_slope * inner.y - inner.j * outer.y_slope) * self.opening).into()
        };
        let inside = Some((g * g, values.as_slice()));
        let (electric, magnetic) = if kind == Kind::Te {
            (None, inside)
        } else {
            (inside, None)
        };
        Pattern {
            kind,
            order,
            cutoff,
            rings: [self.ring(electric, edge), self.ring(magnetic, Number::ZERO)],
            norm: 2.0 * PI * g * g * sum,
        }
    }
}

/// Halves a stretch in which the sign changes until nothing is left of it.
fn root(f: impl Fn(f64) -> f64, mut from: f64, mut to: f64) -> f64 {
    let sign = f(from) > 0.0;
    for _ in 0..60 {
        let middle = (from + to) / 2.0;
        if (f(middle) > 0.0) == sign {
            from = middle;
        } else {
            to = middle;
        }
    }
    (from + to) / 2.0
}

/// Gauss's points and weights, by Newton's method on Legendre's polynomials.
fn legendre(count: usize) -> (Vec<f64>, Vec<f64>) {
    let n = count as f64;
    let one = |i: usize| {
        let mut x = -(PI * (i as f64 + 0.75) / (n + 0.5)).cos();
        let mut slope = 1.0;
        for _ in 0..8 {
            let (mut before, mut now) = (1.0, x);
            for k in 2..=count {
                let k = k as f64;
                (before, now) = (now, ((2.0 * k - 1.0) * x * now - (k - 1.0) * before) / k);
            }
            slope = n * (x * now - before) / (x * x - 1.0);
            x -= now / slope;
        }
        (x, 2.0 / ((1.0 - x * x) * slope * slope))
    };
    (0..count).map(one).unzip()
}

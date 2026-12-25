//! The waves that run between all the barrels of one space, for one shape over its height.

use std::f64::consts::PI;
use std::sync::Arc;

use super::Number;
use super::bessel::{
    growing, growing_scaled, growing_slope, growing_slope_scaled, leaving, leaving_scaled, leaving_slope,
    leaving_slope_scaled,
};
use super::matrix::Matrix;
use super::patterns::{Kind, Patterns};

/// Waves are followed round a barrel at least up to this order.
const ORDER: i32 = 3;
/// Waves that have faded by the 60th power of e on their way are far below any rounding.
const FADED: f64 = 60.0;

/// One barrel in a space.
pub struct Round {
    pub at: [f64; 2],
    pub radius: f64,
    /// Those of its opening, unless it is joined to both planes.
    pub patterns: Option<Arc<Patterns>>,
}

pub struct Barrels<'a> {
    rounds: &'a [Round],
    order: i32,
    /// The least way from the middle of one to that of another.
    nearest: f64,
    /// The barrel that each unknown belongs to, with its patterns and which of them it is.
    unknowns: Vec<(usize, &'a Patterns, usize)>,
}

fn way(a: &Round, b: &Round) -> [f64; 2] {
    [b.at[0] - a.at[0], b.at[1] - a.at[1]]
}

impl<'a> Barrels<'a> {
    pub fn new(rounds: &'a [Round]) -> Self {
        let pairs = (0..rounds.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
        let ways = pairs.map(|(i, j)| {
            let [x, y] = way(&rounds[i], &rounds[j]);
            x.hypot(y)
        });
        let each = |(barrel, round): (usize, &'a Round)| {
            let open = round.patterns.as_deref().into_iter();
            open.flat_map(move |p| (0..p.list.len()).map(move |i| (barrel, p, i)))
        };
        let orders = rounds.iter().filter_map(|r| r.patterns.as_ref()).map(|p| p.order());
        Self {
            nearest: ways.fold(f64::INFINITY, f64::min),
            order: orders.fold(ORDER, i32::max),
            unknowns: rounds.iter().enumerate().flat_map(each).collect(),
            rounds,
        }
    }

    /// How many patterns there are in all.
    pub fn count(&self) -> usize {
        self.unknowns.len()
    }

    /// Whether any pattern drives magnetic waves.
    pub fn turn(&self) -> bool {
        self.unknowns.iter().any(|&(_, p, i)| p.list[i].kind == Kind::Te)
    }

    fn orders(&self) -> usize {
        2 * self.order as usize + 1
    }

    /// Whether waves that fade this fast still reach from one barrel to another.
    pub fn feel_each_other(&self, across: Number) -> bool {
        self.rounds.len() > 1 && across.norm() * self.nearest <= FADED
    }

    /// What each pattern does to each other one by way of other barrels. `across` is how fast waves
    /// fade.
    pub fn between(&self, across: Number, magnetic: bool) -> Matrix {
        let (leave, arrive) = self.through_openings(across, magnetic);
        let travel = self.travel(across);
        let bounce = self.bounce(across, magnetic);
        let size = travel.rows();
        let equations = Matrix::from_fn(size, size, |i, j| {
            Number::from(f64::from(u8::from(i == j))) - bounce[i] * travel[(i, j)]
        });
        match equations.solve(leave) {
            Some(waves) => arrive.times(&travel.times(&waves)),
            None => Matrix::from_fn(self.count(), self.count(), |_, _| f64::NAN.into()),
        }
    }

    /// The waves that each pattern sends out, and what each arriving wave does to each pattern.
    fn through_openings(&self, across: Number, magnetic: bool) -> (Matrix, Matrix) {
        let (waves, count) = (self.rounds.len() * self.orders(), self.unknowns.len());
        let (mut leave, mut arrive) = (Matrix::zero(waves, count), Matrix::zero(count, waves));
        for (x, &(barrel, patterns, i)) in self.unknowns.iter().enumerate() {
            let (pattern, m) = (&patterns.list[i], patterns.list[i].order);
            let share = reflected(m, across * self.rounds[barrel].radius, magnetic);
            let ring = pattern.rings[usize::from(magnetic)].iter().zip(&patterns.points);
            let at = barrel * self.orders() + (m + self.order) as usize;
            for (source, &r) in ring.filter(|(s, _)| **s != Number::ZERO) {
                let wave = growing(m, across * r) + share * leaving(m, across * r);
                leave[(at, x)] -= source * wave;
                arrive[(x, at)] += source.conj() * wave * (2.0 * PI);
            }
        }
        (leave, arrive)
    }

    /// What each barrel sends back of each wave that reaches it.
    fn bounce(&self, across: Number, magnetic: bool) -> Vec<Number> {
        let orders = -self.order..=self.order;
        let of = |round: &Round| {
            let radius = across * round.radius;
            orders.clone().map(move |m| reflected(m, radius, magnetic))
        };
        self.rounds.iter().flat_map(of).collect()
    }

    /// The waves that leave one barrel, as waves arriving at another (Graf's addition theorem).
    fn travel(&self, across: Number) -> Matrix {
        let (count, orders) = (self.rounds.len(), self.orders());
        let mut out = Matrix::zero(count * orders, count * orders);
        for to in 0..count {
            for from in (0..count).filter(|&from| from != to) {
                let [x, y] = way(&self.rounds[from], &self.rounds[to]);
                let (way, angle) = (across * x.hypot(y), y.atan2(x));
                let waves: Vec<Number> = (0..=2 * self.order).map(|m| leaving(m, way)).collect();
                for (i, a) in (-self.order..=self.order).enumerate() {
                    for (j, b) in (-self.order..=self.order).enumerate() {
                        let turn = Number::cis(f64::from(b - a) * angle);
                        let sign = if a % 2 == 0 { 1.0 } else { -1.0 };
                        let wave = waves[(b - a).unsigned_abs() as usize];
                        out[(to * orders + i, from * orders + j)] = wave * turn * sign;
                    }
                }
            }
        }
        out
    }
}

/// How much of an arriving wave leaves a barrel again. On metal the electric wave is zero, and the
/// magnetic one has no slope.
fn reflected(m: i32, radius: Number, magnetic: bool) -> Number {
    if magnetic {
        -growing_slope(m, radius) / leaving_slope(m, radius)
    } else {
        -growing(m, radius) / leaving(m, radius)
    }
}

/// What each pattern does to each other one on the same barrel, as if it were the only barrel.
pub fn alone(across: Number, barrel: f64, patterns: &Patterns, magnetic: bool) -> Matrix {
    let count = patterns.list.len();
    let between: Vec<Matrix> = (0..=patterns.order())
        .map(|m| ring_to_ring(m, across, barrel, &patterns.points, magnetic))
        .collect();
    let mut out = Matrix::zero(count, count);
    for (i, p) in patterns.list.iter().enumerate() {
        for (j, other) in patterns.list.iter().enumerate().filter(|(_, o)| o.order == p.order) {
            let green = &between[p.order.unsigned_abs() as usize];
            let (here, there) = (&p.rings[usize::from(magnetic)], &other.rings[usize::from(magnetic)]);
            let mut sum = Number::ZERO;
            for (k, a) in here.iter().enumerate().filter(|(_, a)| **a != Number::ZERO) {
                let felt: Number = there.iter().enumerate().map(|(l, b)| green[(k, l)] * b).sum();
                sum += a.conj() * felt;
            }
            out[(i, j)] = sum * (-2.0 * PI);
        }
    }
    out
}

/// What a ring of source at one radius does at another: straight, and by way of the barrel.
fn ring_to_ring(m: i32, across: Number, barrel: f64, points: &[f64], magnetic: bool) -> Matrix {
    let at_barrel = across * barrel;
    let share = if magnetic {
        growing_slope_scaled(m, at_barrel) / leaving_slope_scaled(m, at_barrel)
    } else {
        growing_scaled(m, at_barrel) / leaving_scaled(m, at_barrel)
    };
    let grows: Vec<Number> = points.iter().map(|r| growing_scaled(m, across * r)).collect();
    let leaves: Vec<Number> = points.iter().map(|r| leaving_scaled(m, across * r)).collect();
    let real = across.re.abs();
    Matrix::from_fn(points.len(), points.len(), |i, j| {
        // The points stand in order, from the barrel outwards.
        let (low, high) = (i.min(j), i.max(j));
        let straight = grows[low] * leaves[high] * (real * points[low] - across * points[high]).exp();
        let fading = (real + across) * barrel - across * (points[low] + points[high]);
        straight - share * leaves[low] * leaves[high] * fading.exp()
    })
}

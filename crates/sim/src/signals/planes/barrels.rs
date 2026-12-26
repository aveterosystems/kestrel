//! The waves that run between all the barrels of one space, for one shape over its height.

use std::f64::consts::PI;
use std::ops::RangeInclusive;
use std::sync::Arc;

use super::Number;
use super::bessel::{
    growing, growing_scaled, growing_slope, growing_slope_scaled, leaving, leaving_scaled, leaving_slope,
    leaving_slope_scaled,
};
use super::end::End;
use super::matrix::Matrix;
use super::patterns::{Kind, Patterns};

/// The order and the strength of each wave that leaves one place.
pub type Orders = Vec<(i32, Number)>;

/// Waves are followed round a signal via at least up to this order, and round others at most.
const ORDER: i32 = 3;
/// Of what another barrel does to a signal, orders that make less of it than this are left out.
const FAINT: f64 = 1e-4;
/// Waves that have faded by the 60th power of e on their way are far below any rounding.
const FADED: f64 = 60.0;

/// One barrel in a space.
pub struct Round {
    pub signal: bool,
    pub at: [f64; 2],
    pub radius: f64,
    /// Those of its opening, unless it is joined to both planes.
    pub patterns: Option<Arc<Patterns>>,
}

impl Round {
    /// Where waves leave it.
    pub fn edge(&self) -> f64 {
        self.patterns.as_ref().map_or(self.radius, |p| p.opening())
    }
}

pub struct Barrels<'a> {
    rounds: &'a [Round],
    end: Option<End>,
    /// The least way from the middle of one to that of another.
    nearest: f64,
    /// The barrel that each unknown belongs to, with its patterns and which of them it is.
    unknowns: Vec<(usize, &'a Patterns, usize)>,
}

/// The orders that are followed round each barrel, for waves that fade at some speed.
struct Followed {
    /// `None` for a barrel that such waves do not reach.
    orders: Vec<Option<i32>>,
    /// Where those of each barrel begin among all of them.
    starts: Vec<usize>,
    count: usize,
}

impl Followed {
    fn new(rounds: &[Round], across: Number) -> Self {
        let orders: Vec<Option<i32>> = rounds.iter().map(|round| order(round, rounds, across)).collect();
        let mut count = 0;
        let start = |order: &Option<i32>| {
            let start = count;
            count += order.map_or(0, |m| 2 * m as usize + 1);
            start
        };
        Self {
            starts: orders.iter().map(start).collect(),
            orders,
            count,
        }
    }

    /// Every barrel that is followed: which it is, where its waves begin, and their orders.
    fn each(&self) -> impl Iterator<Item = (usize, usize, RangeInclusive<i32>)> {
        let all = self.orders.iter().zip(&self.starts).enumerate();
        all.filter_map(|(barrel, (order, &start))| order.map(|m| (barrel, start, -m..=m)))
    }

    /// The place of one wave among all of them.
    fn place(&self, barrel: usize, m: i32) -> Option<usize> {
        self.orders[barrel].map(|order| self.starts[barrel] + (m + order) as usize)
    }
}

fn way(from: [f64; 2], to: [f64; 2]) -> [f64; 2] {
    [to[0] - from[0], to[1] - from[1]]
}

impl<'a> Barrels<'a> {
    pub fn new(rounds: &'a [Round], end: Option<End>) -> Self {
        let pairs = (0..rounds.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
        let ways = pairs.map(|(i, j)| {
            let [x, y] = way(rounds[i].at, rounds[j].at);
            x.hypot(y)
        });
        let images = rounds.iter().filter_map(|r| Some(2.0 * end?.from(r.at).abs()));
        let each = |(barrel, round): (usize, &'a Round)| {
            let open = round.patterns.as_deref().into_iter();
            open.flat_map(move |p| (0..p.list.len()).map(move |i| (barrel, p, i)))
        };
        Self {
            nearest: ways.chain(images).fold(f64::INFINITY, f64::min),
            unknowns: rounds.iter().enumerate().flat_map(each).collect(),
            rounds,
            end,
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

    /// Whether waves that fade this fast still reach from one barrel to another, or to its own image.
    pub fn feel_each_other(&self, across: Number) -> bool {
        across.norm() * self.nearest <= FADED
    }

    /// What each pattern does to each other one by way of other barrels. `across` is how fast waves
    /// fade.
    pub fn between(&self, across: Number, magnetic: bool) -> Matrix {
        let followed = Followed::new(self.rounds, across);
        let (leave, arrive) = self.through_openings(&followed, across, magnetic);
        let travel = self.travel(&followed, across, magnetic);
        match self.settled(&followed, &travel, across, magnetic).solve(leave) {
            Some(waves) => arrive.times(&travel.times(&waves)),
            None => Matrix::from_fn(self.count(), self.count(), |_, _| f64::NAN.into()),
        }
    }

    /// The electric waves that leave each barrel in the end, for patterns of these strengths: the barrel, and the
    /// order and the strength of each wave. `None` where there is no single answer.
    pub fn waves(&self, across: Number, strengths: &[Number]) -> Option<Vec<(usize, Orders)>> {
        let followed = Followed::new(self.rounds, across);
        let (leave, _) = self.through_openings(&followed, across, false);
        let travel = self.travel(&followed, across, false);
        let leave = leave.times(&Matrix::from_fn(strengths.len(), 1, |i, _| strengths[i]));
        let waves = self.settled(&followed, &travel, across, false).solve(leave)?;
        let of = |(barrel, start, orders): (usize, usize, RangeInclusive<i32>)| {
            let own = orders.enumerate().map(|(i, m)| (m, waves[(start + i, 0)]));
            (barrel, own.collect())
        };
        Some(followed.each().map(of).collect())
    }

    /// The equations that the waves obey once each has met every barrel as often as it will.
    fn settled(&self, followed: &Followed, travel: &Matrix, across: Number, magnetic: bool) -> Matrix {
        let bounce = self.bounce(followed, across, magnetic);
        Matrix::from_fn(travel.rows(), travel.rows(), |i, j| {
            Number::from(f64::from(u8::from(i == j))) - bounce[i] * travel[(i, j)]
        })
    }

    /// The waves that each pattern sends out, and what each arriving wave does to each pattern.
    fn through_openings(&self, followed: &Followed, across: Number, magnetic: bool) -> (Matrix, Matrix) {
        let (waves, count) = (followed.count, self.unknowns.len());
        let (mut leave, mut arrive) = (Matrix::zero(waves, count), Matrix::zero(count, waves));
        for (x, &(barrel, patterns, i)) in self.unknowns.iter().enumerate() {
            let (pattern, m) = (&patterns.list[i], patterns.list[i].order);
            let Some(at) = followed.place(barrel, m) else { continue };
            let share = reflected(m, across * self.rounds[barrel].radius, magnetic);
            let ring = pattern.rings[usize::from(magnetic)].iter().zip(&patterns.points);
            for (source, &r) in ring.filter(|(s, _)| **s != Number::ZERO) {
                let wave = growing(m, across * r) + share * leaving(m, across * r);
                leave[(at, x)] -= source * wave;
                arrive[(x, at)] += source.conj() * wave * (2.0 * PI);
            }
        }
        (leave, arrive)
    }

    /// What each barrel sends back of each wave that reaches it.
    fn bounce(&self, followed: &Followed, across: Number, magnetic: bool) -> Vec<Number> {
        let of = |(barrel, _, orders): (usize, usize, RangeInclusive<i32>)| {
            let radius = across * self.rounds[barrel].radius;
            orders.map(move |m| reflected(m, radius, magnetic))
        };
        followed.each().flat_map(of).collect()
    }

    /// The waves that leave one barrel, as waves arriving at another: straight, and from its image.
    fn travel(&self, followed: &Followed, across: Number, magnetic: bool) -> Matrix {
        let mut out = Matrix::zero(followed.count, followed.count);
        for (to, row, arriving) in followed.each() {
            let to = &self.rounds[to];
            for (from, column, leaves) in followed.each() {
                let from = &self.rounds[from];
                let place = |a: i32, b: i32| {
                    (
                        row + (a + arriving.end()) as usize,
                        column + (b + leaves.end()) as usize,
                    )
                };
                let most = arriving.end() + leaves.end();
                if !std::ptr::eq(from, to) {
                    let arrives = arriving_from(way(from.at, to.at), across, most);
                    for (a, b) in arriving.clone().flat_map(|a| leaves.clone().map(move |b| (a, b))) {
                        out[place(a, b)] += arrives(a, b);
                    }
                }
                if let Some(end) = &self.end {
                    let arrives = arriving_from(way(end.image(from.at), to.at), across, most);
                    for (a, b) in arriving.clone().flat_map(|a| leaves.clone().map(move |b| (a, b))) {
                        out[place(a, b)] += end.turned(b, magnetic) * arrives(a, -b);
                    }
                }
            }
        }
        out
    }
}

/// A wave of one order that has gone some way, as a wave of another order there (Graf's addition
/// theorem). The order of arrival comes first.
fn arriving_from([x, y]: [f64; 2], across: Number, most: i32) -> impl Fn(i32, i32) -> Number {
    let angle = y.atan2(x);
    let waves: Vec<Number> = (0..=most).map(|m| leaving(m, across * x.hypot(y))).collect();
    move |a, b| {
        let sign = if a % 2 == 0 { 1.0 } else { -1.0 };
        waves[(b - a).unsigned_abs() as usize] * Number::cis(f64::from(b - a) * angle) * sign
    }
}

/// How far waves are followed round a barrel, if they get from a signal via to it and back at all. What
/// a thin one does falls with every order by the square of its radius over that way.
fn order(round: &Round, rounds: &[Round], across: Number) -> Option<i32> {
    let own = round.patterns.as_ref().map_or(0, |p| p.order());
    if round.signal {
        return Some(own.max(ORDER));
    }
    let ways = rounds.iter().filter(|r| r.signal).map(|signal| {
        let [x, y] = way(signal.at, round.at);
        (x.hypot(y), signal)
    });
    let (way, signal) = ways.min_by(|a, b| a.0.total_cmp(&b.0))?;
    if signal.patterns.as_ref().is_some_and(|p| p.size.every_wave) {
        return Some(own.max(ORDER));
    }
    let share = (round.radius / way).powi(2);
    let felt = (1..=ORDER).take_while(|&m| share.powi(m) > FAINT).last().unwrap_or(0);
    (2.0 * (way - signal.edge() - round.edge()) * across.re < FADED).then_some(felt.max(own))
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

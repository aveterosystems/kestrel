//! Bessel functions of whole orders, as waves around a barrel need them.
//!
//! An argument out of reach gives NaN, which the answer is checked for once at its end.

use complex_bessel::{besseli, besseli_scaled, besselj, besselk, besselk_scaled, bessely};

use super::Number;

const LOST: Number = Number::new(f64::NAN, f64::NAN);

/// The slope of a function, by the orders on both sides of it.
fn slope(m: i32, f: impl Fn(i32) -> Number, sign: f64) -> Number {
    (f(m - 1) + f(m + 1)) * (sign / 2.0)
}

/// The modified function that grows outwards.
pub fn growing(m: i32, z: Number) -> Number {
    besseli(f64::from(m.abs()), z).unwrap_or(LOST)
}

pub fn growing_slope(m: i32, z: Number) -> Number {
    slope(m, |m| growing(m, z), 1.0)
}

/// The one that dies away, or runs, outwards.
pub fn leaving(m: i32, z: Number) -> Number {
    besselk(f64::from(m.abs()), z).unwrap_or(LOST)
}

pub fn leaving_slope(m: i32, z: Number) -> Number {
    slope(m, |m| leaving(m, z), -1.0)
}

/// Times exp(−|Re z|), so that it stays within reach for any height.
pub fn growing_scaled(m: i32, z: Number) -> Number {
    besseli_scaled(f64::from(m.abs()), z).unwrap_or(LOST)
}

pub fn growing_slope_scaled(m: i32, z: Number) -> Number {
    slope(m, |m| growing_scaled(m, z), 1.0)
}

/// Times exp(z).
pub fn leaving_scaled(m: i32, z: Number) -> Number {
    besselk_scaled(f64::from(m.abs()), z).unwrap_or(LOST)
}

pub fn leaving_slope_scaled(m: i32, z: Number) -> Number {
    slope(m, |m| leaving_scaled(m, z), -1.0)
}

/// The function that dies away outwards at any distance in a range, from a table.
pub struct Table {
    /// The logarithm of the first distance.
    from: f64,
    /// For each order, the value and the slope against that logarithm at every step.
    orders: Vec<Vec<[Number; 2]>>,
}

/// Between two entries, as a share of the distance.
const APART: f64 = 0.005;

impl Table {
    pub fn new(across: Number, order: i32, [nearest, furthest]: [f64; 2]) -> Self {
        let from = nearest.ln();
        let steps = ((furthest.ln() - from) / APART).ceil().max(1.0) as usize;
        let entry = |m: i32, step: usize| {
            let z = across * (from + step as f64 * APART).exp();
            [leaving(m, z), leaving_slope(m, z) * z]
        };
        let one = |m: i32| (0..=steps).map(|step| entry(m, step)).collect();
        Self {
            from,
            orders: (0..=order).map(one).collect(),
        }
    }

    /// `m` is not negative.
    pub fn at(&self, m: i32, way: f64) -> Number {
        let all = &self.orders[m as usize];
        let place = ((way.ln() - self.from) / APART).max(0.0);
        let first = (place as usize).min(all.len() - 2);
        let (t, [a, a_slope], [b, b_slope]) = (place - first as f64, all[first], all[first + 1]);
        // Hermite's cubic.
        let (t2, t3) = (t * t, t * t * t);
        a * (2.0 * t3 - 3.0 * t2 + 1.0)
            + b * (3.0 * t2 - 2.0 * t3)
            + (a_slope * (t3 - 2.0 * t2 + t) + b_slope * (t3 - t2)) * APART
    }
}

/// The two ordinary functions and their slopes, for the patterns across an opening.
#[derive(Clone, Copy)]
pub struct Standing {
    pub j: f64,
    pub y: f64,
    pub j_slope: f64,
    pub y_slope: f64,
}

impl Standing {
    /// `m` is not negative.
    pub fn new(m: i32, x: f64) -> Self {
        let z = Number::new(x, 0.0);
        let below =
            |f: fn(f64, Number) -> Result<Number, complex_bessel::Error>, m: i32| f(f64::from(m), z).unwrap_or(LOST).re;
        let falls = |f| below(f, m - 1) / 2.0 - below(f, m + 1) / 2.0;
        Self {
            j: below(besselj, m),
            y: below(bessely, m),
            j_slope: falls(besselj),
            y_slope: falls(bessely),
        }
    }
}

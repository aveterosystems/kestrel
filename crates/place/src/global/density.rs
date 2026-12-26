//! Pushes bodies apart as if they were charges.
//!
//! J. Lu et al., "ePlace: Electrostatics-based placement using fast Fourier transform and Nesterov's method", ACM
//! TODAES 20(2), 2015, equations 11 to 24: the area of each body is its charge, the potential solves Poisson's
//! equation with no field through the rim, and the field is what pushes. Each side of the board has its own, as in the
//! paper on Cypress, ISPD 2025.
//!
//! On so few squares, products with a table of cosines are as quick as a fast transform and much shorter.

use std::f64::consts::PI;

/// How many squares there are along each axis.
pub(super) const COUNT: usize = 64;
const ALL: usize = COUNT * COUNT;

/// A box by its middle and its size, all in squares.
#[derive(Clone, Copy, Debug)]
pub(super) struct Charge {
    pub at: [f64; 2],
    pub size: [f64; 2],
}

pub(super) struct Field {
    /// By wave and square: `cos(w (x + 1/2))`, and the same with the sine.
    cos: Vec<f64>,
    sin: Vec<f64>,
    /// What stands still, as a share of each square.
    pub still: Vec<f64>,
    push: [Vec<f64>; 2],
}

impl Field {
    pub fn new(still: Vec<f64>) -> Self {
        let table = |of: fn(f64) -> f64| {
            let one = |n: usize| of(PI * (n / COUNT) as f64 * ((n % COUNT) as f64 + 0.5) / COUNT as f64);
            (0..ALL).map(one).collect()
        };
        Self {
            cos: table(f64::cos),
            sin: table(f64::sin),
            still,
            push: [vec![0.0; ALL], vec![0.0; ALL]],
        }
    }

    /// Works out the field of some charges with what stands still.
    pub fn charge(&mut self, charges: &[Charge]) {
        let mut density = self.still.clone();
        for charge in charges {
            each_square(charge, |square, share| density[square] += share);
        }
        // Rows are y and columns are x throughout.
        let waves = across(&self.cos, &down(&self.cos, &density));
        let part = |along: usize| {
            let of = |n: usize| {
                let (v, u) = (
                    (n / COUNT) as f64 * PI / COUNT as f64,
                    (n % COUNT) as f64 * PI / COUNT as f64,
                );
                let square = u * u + v * v;
                // The mean pushes nobody.
                let scale = if n == 0 { 0.0 } else { [u, v][along] / square };
                let halves = [1.0, 0.5][usize::from(n.is_multiple_of(COUNT))] * [1.0, 0.5][usize::from(n / COUNT == 0)];
                waves[n] * scale * halves * 4.0 / ALL as f64
            };
            (0..ALL).map(of).collect::<Vec<f64>>()
        };
        self.push = [
            back_across(&self.sin, &back_down(&self.cos, &part(0))),
            back_across(&self.cos, &back_down(&self.sin, &part(1))),
        ];
    }

    /// Which way a charge is pushed, and how hard.
    pub fn push(&self, charge: &Charge) -> [f64; 2] {
        let mut sum = [0.0; 2];
        each_square(charge, |square, share| {
            sum[0] += share * self.push[0][square];
            sum[1] += share * self.push[1][square];
        });
        sum
    }

    /// The area of the charges that has no room where it is, in squares.
    pub fn too_much(&self, charges: impl Iterator<Item = Charge>) -> f64 {
        let mut density = vec![0.0; ALL];
        for charge in charges {
            each_square(&charge, |square, share| density[square] += share);
        }
        density
            .iter()
            .zip(&self.still)
            .map(|(own, still)| (own + still.min(1.0) - 1.0).clamp(0.0, *own))
            .sum()
    }
}

/// How much of a box is on each square. A box smaller than a square is spread over a whole one, so that it feels the
/// ones next to it (ePlace, section 4.3).
fn each_square(charge: &Charge, mut each: impl FnMut(usize, f64)) {
    let wide = |axis: usize| charge.size[axis].max(1.0);
    let thin = charge.size[0] * charge.size[1] / (wide(0) * wide(1));
    let range = |axis: usize| (charge.at[axis] - wide(axis) / 2.0, charge.at[axis] + wide(axis) / 2.0);
    let ((left, right), (top, bottom)) = (range(0), range(1));
    let place = |v: f64| (v.floor().max(0.0) as usize).min(COUNT - 1);
    for y in place(top)..=place(bottom) {
        let tall = (bottom.min(y as f64 + 1.0) - top.max(y as f64)).max(0.0);
        for x in place(left)..=place(right) {
            let across = (right.min(x as f64 + 1.0) - left.max(x as f64)).max(0.0);
            each(y * COUNT + x, thin * tall * across);
        }
    }
}

/// From squares to waves along each row: `out[r][k] = sum of table[k][x] * values[r][x]`.
fn across(table: &[f64], values: &[f64]) -> Vec<f64> {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let rows = values.chunks(COUNT);
    rows.flat_map(|row| table.chunks(COUNT).map(move |wave| dot(wave, row)))
        .collect()
}

/// The same down each column: `out[k][x] = sum of table[k][r] * values[r][x]`.
fn down(table: &[f64], values: &[f64]) -> Vec<f64> {
    product(|k, r| table[k * COUNT + r], values)
}

/// From waves to squares: `out[r][x] = sum of table[k][x] * waves[r][k]`.
fn back_across(table: &[f64], waves: &[f64]) -> Vec<f64> {
    product(|r, k| waves[r * COUNT + k], table)
}

/// `out[r][x] = sum of table[k][r] * waves[k][x]`.
fn back_down(table: &[f64], waves: &[f64]) -> Vec<f64> {
    product(|r, k| table[k * COUNT + r], waves)
}

fn product(factor: impl Fn(usize, usize) -> f64, rows: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; ALL];
    for (r, to) in out.chunks_mut(COUNT).enumerate() {
        for (k, row) in rows.chunks(COUNT).enumerate() {
            let factor = factor(r, k);
            to.iter_mut().zip(row).for_each(|(to, v)| *to += factor * v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_of_a_wave_is_known() {
        // A density of cos(pi x / 64) has the potential of that over (pi / 64)^2, so the field is a sine.
        let wave = |n: usize| (PI * ((n % COUNT) as f64 + 0.5) / COUNT as f64).cos();
        let mut field = Field::new((0..ALL).map(wave).collect());
        field.charge(&[]);
        for x in 0..COUNT {
            let exact = (PI * (x as f64 + 0.5) / COUNT as f64).sin() * COUNT as f64 / PI;
            assert!((field.push[0][17 * COUNT + x] - exact).abs() < 1e-9 * COUNT as f64);
            assert!(field.push[1][17 * COUNT + x].abs() < 1e-9);
        }
    }

    #[test]
    fn two_charges_push_each_other_away() {
        let mut field = Field::new(vec![0.0; ALL]);
        let charge = |x: f64| Charge {
            at: [x, 32.0],
            size: [4.0, 4.0],
        };
        let pair = [charge(30.0), charge(34.0)];
        field.charge(&pair);
        let (left, right) = (field.push(&pair[0]), field.push(&pair[1]));
        assert!(left[0] < -0.1 && right[0] > 0.1 && (left[0] + right[0]).abs() < 1e-6 * right[0] + 1e-6);
        assert!(left[1].abs() < 1e-6);
        assert_eq!(field.too_much(pair.into_iter()), 0.0);
        assert!((field.too_much([charge(30.0), charge(30.0)].into_iter()) - 16.0).abs() < 1e-9);
    }
}

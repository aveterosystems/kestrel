//! Multigrid built from a matrix alone: ever smaller matrices that stand for the one above.
//!
//! Smoothed aggregation after Vaněk, Mandel and Brezina (Computing 56, 1996), with Chebyshev
//! smoothing (Adams, Brezina, Hu and Tuminaro, J. Comput. Phys. 188, 2003).

use rayon::prelude::*;

use super::Csr;
use super::dense::Dense;
use super::grouping::groups;
use super::matrix::push_row;
use super::parallel::{apply, each};
use crate::Failure;
use crate::control::Control;

/// A tie weaker than this share of its two diagonals is not followed. Halved on every level.
const STRONG: f64 = 0.02;
/// The smoother works on this range of eigenvalues below the largest.
const REACH: f32 = 12.0;

/// One matrix, and the way to the smaller one below it.
struct Level {
    a: Csr<f32>,
    /// One over the diagonal.
    inv: Vec<f32>,
    /// The largest eigenvalue of the matrix divided by its diagonal.
    top: f32,
    /// To the values of the next level, and back.
    down: Csr<f32>,
    up: Csr<f32>,
}

/// Multigrid built from the matrix alone.
pub(crate) struct Multigrid {
    levels: Vec<Level>,
    smallest: Dense,
}

impl Multigrid {
    pub(crate) fn new(a: &Csr<f64>, control: &Control) -> Result<Self, Failure> {
        const SMALL: usize = 400;
        let mut levels = Vec::new();
        let mut a = a.clone();
        while a.rows() > SMALL && levels.len() < 20 {
            control.check()?;
            let Some((level, next)) = Level::new(&a, levels.len()) else {
                break;
            };
            levels.push(level);
            a = next;
        }
        control.check()?;
        let smallest = Dense::new(&a, 4 * SMALL);
        Ok(Self { levels, smallest })
    }

    /// One pass down and up: `b` in, an approximate solution out.
    fn cycle(&self, depth: usize, mut b: Vec<f32>) -> Vec<f32> {
        let Some(level) = self.levels.get(depth) else {
            self.smallest.solve(&mut b);
            return b;
        };
        let mut x = vec![0.0; b.len()];
        level.smooth(&mut x, &mut b);
        let mut small = vec![0.0; level.down.rows()];
        apply(&level.down, &b, &mut small, |_, v| v);
        let small = self.cycle(depth + 1, small);
        let mut step = vec![0.0; x.len()];
        apply(&level.up, &small, &mut step, |_, v| v);
        each(&mut x, &step, |x, s| x + s);
        apply(&level.a, &step, &mut b, |r, v| r - v);
        level.smooth(&mut x, &mut b);
        x
    }

    /// Roughly the values that give these right-hand sides.
    pub(super) fn apply(&self, r: &[f64]) -> Vec<f64> {
        // Scaled so that short numbers never run out of range.
        let size = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if size == 0.0 {
            return vec![0.0; r.len()];
        }
        let x = self.cycle(0, r.iter().map(|v| (v / size) as f32).collect());
        x.iter().map(|&v| v as f64 * size).collect()
    }
}

impl Level {
    /// The level of a matrix, and the matrix below it. `None` when nothing is left to merge: only
    /// values that barely touch each other remain.
    fn new(a: &Csr<f64>, depth: usize) -> Option<(Self, Csr<f64>)> {
        let n = a.rows();
        let diagonal = a.diagonal();
        let inv: Vec<f64> = (0..n)
            .into_par_iter()
            .map(|i| {
                let size = a.row(i).map(|e| e.1.abs()).sum::<f64>() / 2.0;
                if size > 0.0 { 1.0 / size.max(diagonal[i]) } else { 0.0 }
            })
            .collect();
        let limit = STRONG * 0.5f64.powi(depth as i32);
        let strong =
            |i: usize, j: u32, v: f64| v * v > limit * limit * diagonal[i] * diagonal[j as usize] && j as usize != i;
        let (group, count) = groups(a, strong);
        let top = top_eigenvalue(a, &inv);
        if count * 10 > n * 9 || count == 0 {
            return None;
        }
        let omega = 4.0 / 3.0 / top.max(1e-300);
        let up = way_up(a, &group, &diagonal, |i| omega * inv[i], strong);
        let down = up.transposed(count);
        let next = down.times(&a.times(&up, count), count);
        let level = Self {
            a: a.short(),
            inv: inv.iter().map(|&v| v as f32).collect(),
            top: top as f32,
            down: down.short(),
            up: up.short(),
        };
        Some((level, next))
    }

    /// Two Chebyshev steps. `r` is the remainder before, and after.
    fn smooth(&self, x: &mut [f32], r: &mut [f32]) {
        let (high, low) = (self.top, self.top / REACH);
        let (mid, half) = ((high + low) / 2.0, (high - low) / 2.0);
        let mut d: Vec<f32> = r.to_vec();
        each(&mut d, &self.inv, |r, inv| r * inv / mid);
        each(x, &d, |x, d| x + d);
        apply(&self.a, &d, r, |r, v| r - v);
        let sigma = mid / half;
        let rho = 1.0 / (2.0 * sigma - 1.0 / sigma);
        let mut z = r.to_vec();
        each(&mut z, &self.inv, |r, inv| r * inv);
        each(&mut d, &z, |d, z| rho / sigma * d + 2.0 * rho / half * z);
        each(x, &d, |x, d| x + d);
        apply(&self.a, &d, r, |r, v| r - v);
    }
}

/// No eigenvalue of `a` divided by its diagonal is above this (Gershgorin). An estimate would let the
/// smoother push harder, but one that comes out low makes it amplify what it should remove.
fn top_eigenvalue(a: &Csr<f64>, inv: &[f64]) -> f64 {
    (0..a.rows())
        .into_par_iter()
        .map(|i| a.row(i).map(|e| e.1.abs()).sum::<f64>() * inv[i])
        .reduce(|| 0.0, f64::max)
}

/// How each value follows the groups around it: its own group's value, smoothed by one `step`.
fn way_up(
    a: &Csr<f64>,
    group: &[u32],
    diagonal: &[f64],
    step: impl Fn(usize) -> f64 + Sync,
    strong: impl Fn(usize, u32, f64) -> bool + Sync,
) -> Csr<f64> {
    Csr::from_rows(a.rows(), |range, out| {
        let mut row = Vec::new();
        for i in range {
            row.clear();
            // Weak ties move onto the diagonal, so a constant still passes through exactly.
            let weak: f64 = a
                .row(i)
                .filter(|&(j, v)| j as usize != i && !strong(i, j, v))
                .map(|e| e.1)
                .sum();
            let step = step(i);
            if group[i] != u32::MAX {
                row.push((group[i], 1.0 - step * (diagonal[i] + weak)));
                let near = a
                    .row(i)
                    .filter(|&(j, v)| strong(i, j, v) && group[j as usize] != u32::MAX);
                row.extend(near.map(|(j, v)| (group[j as usize], -step * v)));
            }
            push_row(&mut row, out);
        }
    })
}

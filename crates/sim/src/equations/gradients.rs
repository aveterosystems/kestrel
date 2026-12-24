//! Conjugate gradients: improving an answer step by step.

use super::parallel::{apply, dot, each};
use super::{Csr, Multigrid};
use crate::Failure;
use crate::control::Control;

/// How it went.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Solved {
    pub steps: usize,
    /// How far the energy moved from the first guess.
    pub energy: f64,
}

/// Improves `x` until its error in the energy norm is below `goal` of the energy involved, and what
/// goes in comes out: the remainders of the rows are what is missing from the balance, and firm ties
/// can keep those large while the energy is long settled.
/// `known` is that energy when it is already known, so that a good first guess ends early.
pub(crate) fn solve(
    a: &Csr<f64>,
    grid: &Multigrid,
    b: &[f64],
    x: &mut [f64],
    goal: f64,
    known: f64,
    control: &Control,
) -> Result<Solved, Failure> {
    const LIMIT: usize = 500;
    const MISSING: f64 = 20.0;
    let given: f64 = b.iter().map(|v| v.abs()).sum();
    let mut r = b.to_vec();
    apply(a, x, &mut r, |b, v| b - v);
    let mut z = grid.apply(&r);
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut out = Solved::default();
    let mut q = vec![0.0; b.len()];
    let settled = |rz: f64, r: &[f64], energy: f64| {
        (0.0..=goal * goal * known.max(energy)).contains(&rz)
            && r.iter().map(|r| r.abs()).sum::<f64>() <= MISSING * goal * given
    };
    while rz != 0.0 && !settled(rz, &r, out.energy) {
        control.check()?;
        if out.steps == LIMIT || !rz.is_finite() || rz < 0.0 {
            return Err(Failure::NotSolved);
        }
        apply(a, &p, &mut q, |_, v| v);
        let pq = dot(&p, &q);
        if pq.is_nan() || pq <= 0.0 {
            return Err(Failure::NotSolved);
        }
        let step = rz / pq;
        each(x, &p, |x, p| x + step * p);
        each(&mut r, &q, |r, q| r - step * q);
        out.energy += step * rz;
        out.steps += 1;
        z = grid.apply(&r);
        let next = dot(&r, &z);
        let keep = next / rz;
        each(&mut p, &z, |p, z| z + keep * p);
        rz = next;
    }
    Ok(out)
}

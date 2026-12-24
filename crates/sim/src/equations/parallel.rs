//! Sums over long lists of numbers, shared out in pieces of a fixed size.

use rayon::prelude::*;

use super::Csr;

/// Rows handled as one piece of parallel work.
pub(super) const CHUNK: usize = 4096;

/// The numbers a matrix can hold: short ones for the rough work, long ones for the answer.
pub(super) trait Real:
    Copy + Send + Sync + Default + std::ops::Mul<Output = Self> + std::ops::AddAssign
{
}
impl Real for f32 {}
impl Real for f64 {}

/// `y = f(old y, a x)`, row by row.
pub(super) fn apply<T: Real>(a: &Csr<T>, x: &[T], y: &mut [T], f: impl Fn(T, T) -> T + Sync) {
    let work = |(c, y): (usize, &mut [T])| {
        for (i, y) in y.iter_mut().enumerate() {
            let i = c * CHUNK + i;
            let span = a.ptr[i] as usize..a.ptr[i + 1] as usize;
            let mut sum = T::default();
            for (&c, &v) in a.col[span.clone()].iter().zip(&a.val[span]) {
                sum += v * x[c as usize];
            }
            *y = f(*y, sum);
        }
    };
    if y.len() <= CHUNK {
        work((0, y));
    } else {
        y.par_chunks_mut(CHUNK).enumerate().for_each(work);
    }
}

/// Added up in fixed pieces, so the result is the same on any number of threads.
pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    let one = |(a, b): (&[f64], &[f64])| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    if a.len() <= CHUNK {
        return one((a, b));
    }
    let parts: Vec<f64> = a.par_chunks(CHUNK).zip(b.par_chunks(CHUNK)).map(one).collect();
    parts.iter().sum()
}

/// `y = f(y, x)` for every value.
pub(super) fn each<T: Real>(y: &mut [T], x: &[T], f: impl Fn(T, T) -> T + Sync) {
    let work = |(y, x): (&mut [T], &[T])| y.iter_mut().zip(x).for_each(|(y, x)| *y = f(*y, *x));
    if y.len() <= CHUNK {
        work((y, x));
    } else {
        y.par_chunks_mut(CHUNK).zip(x.par_chunks(CHUNK)).for_each(work);
    }
}

//! The smallest matrix of a multigrid, solved directly.

use super::Csr;

/// A matrix ready to be solved.
pub(super) struct Dense {
    rows: usize,
    /// Its lower triangle, row by row and factorised. Only its diagonal when it has too many rows.
    values: Vec<f64>,
}

impl Dense {
    pub(super) fn new(a: &Csr<f64>, most_rows: usize) -> Self {
        let rows = a.rows();
        let values = if rows <= most_rows {
            factorise(a)
        } else {
            // shortcut: thousands of separate pieces are only smoothed here, worth a sparse
            // factorisation if a board ever needs many iterations because of it.
            a.diagonal()
        };
        Self { rows, values }
    }

    /// Right-hand sides in, values out.
    pub(super) fn solve(&self, b: &mut [f32]) {
        let (n, l) = (self.rows, &self.values);
        if l.len() < n * n {
            b.iter_mut()
                .zip(l)
                .for_each(|(b, d)| *b = if *d > 0.0 { *b / *d as f32 } else { 0.0 });
            return;
        }
        let mut x: Vec<f64> = b.iter().map(|&v| v as f64).collect();
        for i in 0..n {
            let sum: f64 = l[i * n..i * n + i].iter().zip(&x).map(|(l, x)| l * x).sum();
            x[i] = (x[i] - sum) * l[i * n + i];
        }
        for i in (0..n).rev() {
            x[i] *= l[i * n + i];
            let v = x[i];
            x[..i].iter_mut().zip(&l[i * n..]).for_each(|(x, l)| *x -= l * v);
        }
        b.iter_mut().zip(&x).for_each(|(b, x)| *b = *x as f32);
    }
}

/// Lower triangle with one over each pivot on the diagonal. A row that adds nothing gets zero.
fn factorise(a: &Csr<f64>) -> Vec<f64> {
    let n = a.rows();
    let mut l = vec![0.0; n * n];
    for i in 0..n {
        for (j, v) in a.row(i).filter(|e| e.0 as usize <= i) {
            l[i * n + j as usize] += v;
        }
    }
    for i in 0..n {
        let before = l[i * n + i];
        for j in 0..=i {
            let (upper, lower) = l.split_at_mut(i * n);
            let sum: f64 = if j == i {
                lower[..i].iter().map(|v| v * v).sum()
            } else {
                lower[..j].iter().zip(&upper[j * n..]).map(|(a, b)| a * b).sum()
            };
            let v = lower[j] - sum;
            lower[j] = if j < i {
                v * upper[j * n + j]
            } else if v > 1e-13 * before {
                1.0 / v.sqrt()
            } else {
                0.0
            };
        }
    }
    l
}

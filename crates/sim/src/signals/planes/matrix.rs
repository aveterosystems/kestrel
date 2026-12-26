//! Small sets of equations with complex figures.

use std::ops::{Index, IndexMut};

use super::Number;

/// Row after row.
#[derive(Clone, Debug)]
pub struct Matrix {
    columns: usize,
    cells: Vec<Number>,
}

impl Index<(usize, usize)> for Matrix {
    type Output = Number;
    fn index(&self, (row, column): (usize, usize)) -> &Number {
        &self.cells[row * self.columns + column]
    }
}

impl IndexMut<(usize, usize)> for Matrix {
    fn index_mut(&mut self, (row, column): (usize, usize)) -> &mut Number {
        &mut self.cells[row * self.columns + column]
    }
}

impl Matrix {
    pub fn zero(rows: usize, columns: usize) -> Self {
        Self {
            columns,
            cells: vec![Number::ZERO; rows * columns],
        }
    }

    pub fn from_fn(rows: usize, columns: usize, cell: impl Fn(usize, usize) -> Number) -> Self {
        let cells = (0..rows * columns).map(|k| cell(k / columns, k % columns)).collect();
        Self { columns, cells }
    }

    pub fn rows(&self) -> usize {
        self.cells.len().checked_div(self.columns).unwrap_or(0)
    }

    pub fn is_finite(&self) -> bool {
        self.cells.iter().all(|c| c.is_finite())
    }

    pub fn scale(&mut self, by: Number) {
        self.cells.iter_mut().for_each(|c| *c *= by);
    }

    /// Adds a share of another one of the same size.
    pub fn add(&mut self, share: f64, other: &Self) {
        self.cells
            .iter_mut()
            .zip(&other.cells)
            .for_each(|(a, b)| *a += b * share);
    }

    /// Puts a smaller square one on the diagonal, from a place on.
    pub fn lay(&mut self, start: usize, other: &Self) {
        for i in 0..other.rows() {
            (0..other.columns).for_each(|j| self[(start + i, start + j)] = other[(i, j)]);
        }
    }

    pub fn times(&self, other: &Self) -> Self {
        Self::from_fn(self.rows(), other.columns, |i, j| {
            (0..self.columns).map(|k| self[(i, k)] * other[(k, j)]).sum()
        })
    }

    /// Finds X in `self · X = right`, by elimination with the largest pivot. `None` when there is no
    /// single answer.
    pub fn solve(mut self, mut right: Self) -> Option<Self> {
        let n = self.columns;
        for k in 0..n {
            let largest = |&a: &usize, &b: &usize| self[(a, k)].norm_sqr().total_cmp(&self[(b, k)].norm_sqr());
            let best = (k..n).max_by(largest)?;
            self.swap(k, best);
            right.swap(k, best);
            let pivot = self[(k, k)];
            if pivot == Number::ZERO || !pivot.is_finite() {
                return None;
            }
            for i in k + 1..n {
                let share = self[(i, k)] / pivot;
                self.take(i, k, share, k);
                right.take(i, k, share, 0);
            }
        }
        for k in (0..n).rev() {
            let pivot = self[(k, k)];
            (0..right.columns).for_each(|j| right[(k, j)] /= pivot);
            for i in 0..k {
                right.take(i, k, self[(i, k)], 0);
            }
        }
        Some(right)
    }

    fn swap(&mut self, a: usize, b: usize) {
        (0..self.columns).for_each(|j| self.cells.swap(a * self.columns + j, b * self.columns + j));
    }

    /// Takes a share of row `of` from row `row`, from one column on.
    fn take(&mut self, row: usize, of: usize, share: Number, from: usize) {
        for j in from..self.columns {
            let cell = self[(of, j)];
            self[(row, j)] -= share * cell;
        }
    }
}

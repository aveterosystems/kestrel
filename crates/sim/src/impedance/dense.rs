//! Small full matrices: solving them, and the roots and modes of symmetric ones.

/// A square matrix, row after row.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Square {
    pub size: usize,
    pub cells: Vec<f64>,
}

impl Square {
    pub fn zero(size: usize) -> Self {
        Self {
            size,
            cells: vec![0.0; size * size],
        }
    }

    pub fn from_fn(size: usize, cell: impl Fn(usize, usize) -> f64) -> Self {
        let cells = (0..size * size).map(|k| cell(k / size, k % size)).collect();
        Self { size, cells }
    }

    pub fn at(&self, row: usize, column: usize) -> f64 {
        self.cells[row * self.size + column]
    }

    pub fn row_mut(&mut self, row: usize) -> &mut [f64] {
        &mut self.cells[row * self.size..(row + 1) * self.size]
    }

    pub fn scaled(&self, by: f64) -> Self {
        Self::from_fn(self.size, |i, j| self.at(i, j) * by)
    }

    pub fn times(&self, other: &Self) -> Self {
        Self::from_fn(self.size, |i, j| {
            (0..self.size).map(|k| self.at(i, k) * other.at(k, j)).sum()
        })
    }

    pub fn transposed(&self) -> Self {
        Self::from_fn(self.size, |i, j| self.at(j, i))
    }

    /// The mean of the matrix and its transpose.
    pub fn symmetric(&self) -> Self {
        Self::from_fn(self.size, |i, j| (self.at(i, j) + self.at(j, i)) / 2.0)
    }

    pub fn apply(&self, x: &[f64]) -> Vec<f64> {
        self.cells
            .chunks(self.size)
            .map(|row| row.iter().zip(x).map(|(a, b)| a * b).sum())
            .collect()
    }

    /// What a pair of vectors makes of it: `x · M y`.
    pub fn between(&self, x: &[f64], y: &[f64]) -> f64 {
        x.iter().zip(self.apply(y)).map(|(a, b)| a * b).sum()
    }

    /// `None` when it cannot be inverted.
    pub fn inverse(self) -> Option<Self> {
        let size = self.size;
        let factors = Factors::new(self)?;
        let columns: Vec<Vec<f64>> = (0..size)
            .map(|j| factors.solve(&(0..size).map(|i| f64::from(u8::from(i == j))).collect::<Vec<_>>()))
            .collect();
        Some(Self::from_fn(size, |i, j| columns[j][i]))
    }
}

/// A matrix taken apart into a lower and an upper triangle, so that it can be solved many times.
pub(super) struct Factors {
    triangles: Square,
    /// Which row of the matrix ended up in each place.
    order: Vec<usize>,
}

impl Factors {
    /// `None` when the equations have no single answer.
    pub fn new(mut matrix: Square) -> Option<Self> {
        let n = matrix.size;
        let mut order: Vec<usize> = (0..n).collect();
        for k in 0..n {
            let best = (k..n).max_by(|&a, &b| matrix.at(a, k).abs().total_cmp(&matrix.at(b, k).abs()))?;
            let pivot = matrix.at(best, k);
            if pivot == 0.0 || !pivot.is_finite() {
                return None;
            }
            if best != k {
                order.swap(best, k);
                let (upper, lower) = matrix.cells.split_at_mut(best * n);
                upper[k * n..(k + 1) * n].swap_with_slice(&mut lower[..n]);
            }
            let (upper, lower) = matrix.cells.split_at_mut((k + 1) * n);
            let source = &upper[k * n + k + 1..];
            for row in lower.chunks_exact_mut(n) {
                let share = row[k] / pivot;
                row[k] = share;
                for (a, b) in row[k + 1..].iter_mut().zip(source) {
                    *a -= share * b;
                }
            }
        }
        Some(Self {
            triangles: matrix,
            order,
        })
    }

    pub fn solve(&self, right: &[f64]) -> Vec<f64> {
        let n = self.triangles.size;
        let mut x: Vec<f64> = self.order.iter().map(|&i| right[i]).collect();
        let known = |row: &[f64], x: &[f64]| row.iter().zip(x).map(|(a, b)| a * b).sum::<f64>();
        for (i, row) in self.triangles.cells.chunks_exact(n).enumerate() {
            x[i] -= known(&row[..i], &x[..i]);
        }
        for (i, row) in self.triangles.cells.chunks_exact(n).enumerate().rev() {
            x[i] = (x[i] - known(&row[i + 1..], &x[i + 1..])) / row[i];
        }
        x
    }
}

/// The lower triangle whose product with its own transpose is `matrix`. `None` unless the matrix is
/// symmetric and positive.
pub(super) fn cholesky(matrix: &Square) -> Option<Square> {
    let mut lower = Square::zero(matrix.size);
    for i in 0..matrix.size {
        for j in 0..=i {
            let rest = matrix.at(i, j) - (0..j).map(|k| lower.at(i, k) * lower.at(j, k)).sum::<f64>();
            lower.row_mut(i)[j] = match i == j {
                true if rest > 0.0 => rest.sqrt(),
                true => return None,
                false => rest / lower.at(j, j),
            };
        }
    }
    Some(lower)
}

/// The inverse square root of a symmetric positive matrix, by Jacobi's rotations.
pub(super) fn inverse_root(matrix: &Square) -> Option<Square> {
    let n = matrix.size;
    let mut left = matrix.clone();
    let mut modes = Square::from_fn(n, |i, j| f64::from(u8::from(i == j)));
    let size: f64 = matrix.cells.iter().map(|c| c * c).sum();
    // Each sweep squares what is left, so a handful is enough for any size.
    for _ in 0..30 {
        let mut off = 0.0;
        for p in 0..n {
            for q in p + 1..n {
                off += left.at(p, q).powi(2);
                rotate(&mut left, &mut modes, p, q);
            }
        }
        if off <= 1e-30 * size {
            break;
        }
    }
    if (0..n).any(|i| left.at(i, i) <= 0.0) {
        return None;
    }
    Some(Square::from_fn(n, |i, j| {
        (0..n)
            .map(|k| modes.at(i, k) * modes.at(j, k) / left.at(k, k).sqrt())
            .sum()
    }))
}

/// One turn that makes the cell at `p`, `q` zero.
fn rotate(matrix: &mut Square, modes: &mut Square, p: usize, q: usize) {
    let off = matrix.at(p, q);
    if off == 0.0 {
        return;
    }
    let slope = (matrix.at(q, q) - matrix.at(p, p)) / (2.0 * off);
    let tangent = slope.signum() / (slope.abs() + slope.hypot(1.0));
    let cos = 1.0 / tangent.hypot(1.0);
    let sin = tangent * cos;
    let turn = |a: f64, b: f64| (cos * a - sin * b, sin * a + cos * b);
    for k in 0..matrix.size {
        let (a, b) = turn(matrix.at(k, p), matrix.at(k, q));
        (matrix.row_mut(k)[p], matrix.row_mut(k)[q]) = (a, b);
        let (a, b) = turn(modes.at(k, p), modes.at(k, q));
        (modes.row_mut(k)[p], modes.row_mut(k)[q]) = (a, b);
    }
    for k in 0..matrix.size {
        let (a, b) = turn(matrix.at(p, k), matrix.at(q, k));
        (matrix.row_mut(p)[k], matrix.row_mut(q)[k]) = (a, b);
    }
}

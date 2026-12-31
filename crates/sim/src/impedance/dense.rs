//! Small full matrices: solving them, and the roots and modes of symmetric ones.

/// A square matrix, row after row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Square {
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
        let factors = Factors::new(self, size)?;
        let columns: Vec<Vec<f64>> = (0..size)
            .map(|j| factors.solve(&(0..size).map(|i| f64::from(u8::from(i == j))).collect::<Vec<_>>()))
            .collect();
        Some(Self::from_fn(size, |i, j| columns[j][i]))
    }
}

/// How many columns are taken at once. With one at a time most of the work is waiting for memory.
const BLOCK: usize = 8;

/// A matrix taken apart into a lower and an upper triangle, so that it can be solved many times.
pub(super) struct Factors {
    triangles: Square,
    /// Which row of the matrix ended up in each place.
    order: Vec<usize>,
}

impl Factors {
    /// The first `lead` equations hold on their own for the first `lead` unknowns, and can be solved
    /// without the rest. `None` when the equations have no single answer.
    pub fn new(mut matrix: Square, lead: usize) -> Option<Self> {
        let n = matrix.size;
        let mut order: Vec<usize> = (0..n).collect();
        let mut from = 0;
        while from < n {
            let until = if from < lead { lead } else { n };
            let to = (from + BLOCK).min(until);
            for k in from..to {
                let best = (k..until).max_by(|&a, &b| matrix.at(a, k).abs().total_cmp(&matrix.at(b, k).abs()))?;
                let pivot = matrix.at(best, k);
                if pivot == 0.0 || !pivot.is_finite() {
                    return None;
                }
                if best != k {
                    order.swap(best, k);
                    let (upper, lower) = matrix.cells.split_at_mut(best * n);
                    upper[k * n..(k + 1) * n].swap_with_slice(&mut lower[..n]);
                }
                matrix.clear_column(k, to);
            }
            matrix.clear_right(from, to);
            from = to;
        }
        Some(Self {
            triangles: matrix,
            order,
        })
    }

    /// Solves as many equations as there are figures in `right`: all, or those that lead.
    pub fn solve(&self, right: &[f64]) -> Vec<f64> {
        let n = right.len();
        let rows = || {
            self.triangles
                .cells
                .chunks_exact(self.triangles.size)
                .take(n)
                .enumerate()
        };
        let mut x: Vec<f64> = self.order[..n].iter().map(|&i| right[i]).collect();
        let known = |row: &[f64], x: &[f64]| row.iter().zip(x).map(|(a, b)| a * b).sum::<f64>();
        for (i, row) in rows() {
            x[i] -= known(&row[..i], &x[..i]);
        }
        for (i, row) in rows().rev() {
            x[i] = (x[i] - known(&row[i + 1..n], &x[i + 1..])) / row[i];
        }
        x
    }
}

impl Square {
    /// Takes row `k` from every row below, so that column `k` is cleared, as far as column `to`. The
    /// shares taken are kept in the cleared cells.
    fn clear_column(&mut self, k: usize, to: usize) {
        let n = self.size;
        let (upper, lower) = self.cells.split_at_mut((k + 1) * n);
        let source = &upper[k * n..];
        for row in lower.chunks_exact_mut(n) {
            let share = row[k] / source[k];
            row[k] = share;
            take(&mut row[k + 1..to], share, &source[k + 1..to]);
        }
    }

    /// Does the same for the rest of each row, for all columns from `from` to `to` at once.
    fn clear_right(&mut self, from: usize, to: usize) {
        let n = self.size;
        for i in from + 1..to {
            let (upper, lower) = self.cells.split_at_mut(i * n);
            let (shares, rest) = lower[..n].split_at_mut(to);
            for k in from..i {
                take(rest, shares[k], &upper[k * n + to..(k + 1) * n]);
            }
        }
        let (upper, lower) = self.cells.split_at_mut(to * n);
        let sources: Vec<&[f64]> = upper[from * n..].chunks_exact(n).map(|row| &row[to..]).collect();
        for row in lower.chunks_exact_mut(n) {
            let (shares, rest) = row.split_at_mut(to);
            take_all(rest, &shares[from..], &sources);
        }
    }
}

fn take(row: &mut [f64], share: f64, source: &[f64]) {
    for (a, b) in row.iter_mut().zip(source) {
        *a -= share * b;
    }
}

fn take_all(row: &mut [f64], shares: &[f64], sources: &[&[f64]]) {
    let (Ok(s), &[a, b, c, d, e, f, g, h]) = (<&[f64; BLOCK]>::try_from(shares), sources) else {
        return shares.iter().zip(sources).for_each(|(s, b)| take(row, *s, b));
    };
    // Equal lengths, said once, let the compiler leave out the checks inside the loop.
    let n = row.len();
    let (a, b, c, d) = (&a[..n], &b[..n], &c[..n], &d[..n]);
    let (e, f, g, h) = (&e[..n], &f[..n], &g[..n], &h[..n]);
    for j in 0..n {
        row[j] -= (s[0] * a[j] + s[1] * b[j] + s[2] * c[j] + s[3] * d[j])
            + (s[4] * e[j] + s[5] * f[j] + s[6] * g[j] + s[7] * h[j]);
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

/// The inverse square root of a symmetric positive matrix.
pub(super) fn inverse_root(matrix: &Square) -> Option<Square> {
    let (values, modes) = eigen(matrix);
    if values.iter().any(|v| *v <= 0.0) {
        return None;
    }
    let n = matrix.size;
    Some(Square::from_fn(n, |i, j| {
        (0..n).map(|k| modes.at(i, k) * modes.at(j, k) / values[k].sqrt()).sum()
    }))
}

/// The eigenvalues of a symmetric matrix, and its eigenvectors as the columns of the other, by Jacobi's rotations.
pub(super) fn eigen(matrix: &Square) -> (Vec<f64>, Square) {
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
    ((0..n).map(|i| left.at(i, i)).collect(), modes)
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

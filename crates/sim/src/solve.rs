//! Solving large sets of linear equations: conjugate gradients, sped up by algebraic multigrid.
//!
//! Smoothed aggregation after Vaněk, Mandel and Brezina (Computing 56, 1996), with Chebyshev
//! smoothing (Adams, Brezina, Hu and Tuminaro, J. Comput. Phys. 188, 2003). Results do not depend
//! on the number of threads.

use rayon::prelude::*;

use crate::Failure;
use crate::control::Control;

/// Rows handled as one piece of parallel work.
const CHUNK: usize = 4096;
/// A tie weaker than this share of its two diagonals is not followed. Halved on every level.
const STRONG: f64 = 0.02;
/// The smoother works on this range of eigenvalues below the largest.
const REACH: f32 = 12.0;

/// Row, column and value.
pub(crate) type Entry = (u32, u32, f64);

#[derive(Clone, Debug, Default)]
pub(crate) struct Csr<T> {
    pub ptr: Vec<u32>,
    pub col: Vec<u32>,
    pub val: Vec<T>,
}

impl<T: Copy + Send + Sync> Csr<T> {
    pub(crate) fn rows(&self) -> usize {
        self.ptr.len().saturating_sub(1)
    }

    pub(crate) fn row(&self, i: usize) -> impl Iterator<Item = (u32, T)> + '_ {
        let span = self.ptr[i] as usize..self.ptr[i + 1] as usize;
        self.col[span.clone()]
            .iter()
            .copied()
            .zip(self.val[span].iter().copied())
    }

    /// Builds from rows made in parallel, `chunk` rows at a time.
    fn from_rows(rows: usize, make: impl Fn(std::ops::Range<usize>, &mut Rows<T>) + Sync) -> Self {
        let parts: Vec<Rows<T>> = (0..rows.div_ceil(CHUNK))
            .into_par_iter()
            .map(|c| {
                let mut out = Rows::default();
                make(c * CHUNK..((c + 1) * CHUNK).min(rows), &mut out);
                out
            })
            .collect();
        let total = parts.iter().map(|p| p.col.len()).sum();
        let mut out = Self {
            ptr: Vec::with_capacity(rows + 1),
            col: Vec::with_capacity(total),
            val: Vec::with_capacity(total),
        };
        out.ptr.push(0);
        for p in parts {
            let base = out.col.len() as u32;
            out.ptr.extend(p.ends.iter().map(|e| base + e));
            out.col.extend(p.col);
            out.val.extend(p.val);
        }
        out
    }

    fn transposed(&self, cols: usize) -> Self {
        let mut ptr = vec![0u32; cols + 1];
        self.col.iter().for_each(|&c| ptr[c as usize + 1] += 1);
        for i in 0..cols {
            ptr[i + 1] += ptr[i];
        }
        let mut next = ptr.clone();
        let mut col = vec![0u32; self.col.len()];
        let mut val = self.val.clone();
        for i in 0..self.rows() {
            for (c, v) in self.row(i) {
                let at = &mut next[c as usize];
                col[*at as usize] = i as u32;
                val[*at as usize] = v;
                *at += 1;
            }
        }
        Self { ptr, col, val }
    }
}

struct Rows<T> {
    ends: Vec<u32>,
    col: Vec<u32>,
    val: Vec<T>,
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Self {
            ends: vec![],
            col: vec![],
            val: vec![],
        }
    }
}

impl Csr<f64> {
    /// Adds up entries given in any order, sorted by column in each row.
    pub(crate) fn from_entries(rows: usize, entries: &[Entry]) -> Self {
        let mut ptr = vec![0u32; rows + 1];
        entries.iter().for_each(|e| ptr[e.0 as usize + 1] += 1);
        for i in 0..rows {
            ptr[i + 1] += ptr[i];
        }
        let mut next = ptr.clone();
        let mut sorted = vec![(0u32, 0.0); entries.len()];
        for &(r, c, v) in entries {
            sorted[next[r as usize] as usize] = (c, v);
            next[r as usize] += 1;
        }
        Self::from_rows(rows, |range, out| {
            let mut row = Vec::new();
            for i in range {
                row.clear();
                row.extend_from_slice(&sorted[ptr[i] as usize..ptr[i + 1] as usize]);
                push_row(&mut row, out);
            }
        })
    }

    /// Puts matrices down the diagonal, each with its first row, and adds loose entries on top.
    pub(crate) fn stacked(rows: usize, blocks: &[(usize, Csr<f64>)], loose: &[Entry]) -> Self {
        let loose = Self::from_entries(rows, loose);
        Self::from_rows(rows, |range, out| {
            let mut row = Vec::new();
            for i in range {
                row.clear();
                let b = blocks.partition_point(|(first, _)| *first <= i);
                if let Some((first, m)) = b.checked_sub(1).map(|b| &blocks[b])
                    && i - first < m.rows()
                {
                    row.extend(m.row(i - first).map(|(c, v)| (c + *first as u32, v)));
                }
                row.extend(loose.row(i));
                push_row(&mut row, out);
            }
        })
    }

    pub(crate) fn add_diagonal(&mut self, i: usize, v: f64) {
        let span = self.ptr[i] as usize..self.ptr[i + 1] as usize;
        if let Ok(at) = self.col[span.clone()].binary_search(&(i as u32)) {
            self.val[span.start + at] += v;
        }
    }

    pub(crate) fn diagonal(&self) -> Vec<f64> {
        (0..self.rows())
            .map(|i| self.row(i).filter(|e| e.0 as usize == i).map(|e| e.1).sum())
            .collect()
    }

    fn times(&self, other: &Self, cols: usize) -> Self {
        Self::from_rows(self.rows(), |range, out| {
            let mut place = vec![u32::MAX; cols];
            let mut row: Vec<(u32, f64)> = Vec::new();
            for i in range {
                row.clear();
                for (k, a) in self.row(i) {
                    for (j, b) in other.row(k as usize) {
                        let at = &mut place[j as usize];
                        if *at == u32::MAX {
                            *at = row.len() as u32;
                            row.push((j, 0.0));
                        }
                        row[*at as usize].1 += a * b;
                    }
                }
                row.iter().for_each(|e| place[e.0 as usize] = u32::MAX);
                out.col.extend(row.iter().map(|e| e.0));
                out.val.extend(row.iter().map(|e| e.1));
                out.ends.push(out.col.len() as u32);
            }
        })
    }

    fn short(&self) -> Csr<f32> {
        Csr {
            ptr: self.ptr.clone(),
            col: self.col.clone(),
            val: self.val.iter().map(|&v| v as f32).collect(),
        }
    }
}

fn push_row(row: &mut [(u32, f64)], out: &mut Rows<f64>) {
    row.sort_unstable_by_key(|e| e.0);
    let mut last = u32::MAX;
    for &(c, v) in row.iter() {
        match out.val.last_mut() {
            Some(sum) if c == last => *sum += v,
            _ => {
                out.col.push(c);
                out.val.push(v);
                last = c;
            }
        }
    }
    out.ends.push(out.col.len() as u32);
}

trait Real: Copy + Send + Sync + Default + std::ops::Mul<Output = Self> + std::ops::AddAssign {}
impl Real for f32 {}
impl Real for f64 {}

/// `y = f(old y, a x)`, row by row.
fn apply<T: Real>(a: &Csr<T>, x: &[T], y: &mut [T], f: impl Fn(T, T) -> T + Sync) {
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
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let one = |(a, b): (&[f64], &[f64])| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    if a.len() <= CHUNK {
        return one((a, b));
    }
    let parts: Vec<f64> = a.par_chunks(CHUNK).zip(b.par_chunks(CHUNK)).map(one).collect();
    parts.iter().sum()
}

/// `y = f(y, x)` for every value.
fn each<T: Real>(y: &mut [T], x: &[T], f: impl Fn(T, T) -> T + Sync) {
    let work = |(y, x): (&mut [T], &[T])| y.iter_mut().zip(x).for_each(|(y, x)| *y = f(*y, *x));
    if y.len() <= CHUNK {
        work((y, x));
    } else {
        y.par_chunks_mut(CHUNK).zip(x.par_chunks(CHUNK)).for_each(work);
    }
}

struct Level {
    a: Csr<f32>,
    /// One over the diagonal.
    inv: Vec<f32>,
    /// The largest eigenvalue of the matrix divided by its diagonal.
    top: f32,
    down: Csr<f32>,
    up: Csr<f32>,
}

/// Multigrid built from the matrix alone.
pub(crate) struct Multigrid {
    levels: Vec<Level>,
    /// The smallest matrix, factorised: a dense lower triangle, row by row.
    dense: Vec<f64>,
    coarse: usize,
}

/// Groups each value with those it is strongly tied to. `u32::MAX` marks one with no strong ties.
fn groups(a: &Csr<f64>, strong: impl Fn(usize, u32, f64) -> bool) -> (Vec<u32>, usize) {
    const NONE: u32 = u32::MAX;
    let n = a.rows();
    let mut group = vec![NONE; n];
    let mut count = 0u32;
    let ties = |i: usize| a.row(i).filter(move |e| e.0 as usize != i);
    for i in 0..n {
        if group[i] != NONE {
            continue;
        }
        let (mut any, mut clear) = (false, true);
        for (j, v) in ties(i) {
            if strong(i, j, v) {
                any = true;
                clear &= group[j as usize] == NONE;
            }
        }
        if any && clear {
            group[i] = count;
            for (j, v) in ties(i) {
                if strong(i, j, v) {
                    group[j as usize] = count;
                }
            }
            count += 1;
        }
    }
    let first = group.clone();
    for (i, group) in group.iter_mut().enumerate().filter(|g| *g.1 == NONE) {
        let near = ties(i).filter(|&(j, v)| strong(i, j, v) && first[j as usize] != NONE);
        if let Some((j, _)) = near.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())) {
            *group = first[j as usize];
        }
    }
    for i in 0..n {
        if group[i] == NONE && ties(i).any(|(j, v)| strong(i, j, v)) {
            group[i] = count;
            for (j, v) in ties(i) {
                if strong(i, j, v) && group[j as usize] == NONE {
                    group[j as usize] = count;
                }
            }
            count += 1;
        }
    }
    (group, count as usize)
}

/// No eigenvalue of `a` divided by its diagonal is above this (Gershgorin). An estimate would let the
/// smoother push harder, but one that comes out low makes it amplify what it should remove.
fn top_eigenvalue(a: &Csr<f64>, inv: &[f64]) -> f64 {
    (0..a.rows())
        .into_par_iter()
        .map(|i| a.row(i).map(|e| e.1.abs()).sum::<f64>() * inv[i])
        .reduce(|| 0.0, f64::max)
}

impl Multigrid {
    pub(crate) fn new(a: &Csr<f64>, control: &Control) -> Result<Self, Failure> {
        const DENSE: usize = 400;
        let mut levels = Vec::new();
        let mut a = a.clone();
        while a.rows() > DENSE && levels.len() < 20 {
            control.check()?;
            let n = a.rows();
            let diagonal = a.diagonal();
            let inv: Vec<f64> = (0..n)
                .into_par_iter()
                .map(|i| {
                    let size = a.row(i).map(|e| e.1.abs()).sum::<f64>() / 2.0;
                    if size > 0.0 { 1.0 / size.max(diagonal[i]) } else { 0.0 }
                })
                .collect();
            let limit = STRONG * 0.5f64.powi(levels.len() as i32);
            let strong = |i: usize, j: u32, v: f64| {
                v * v > limit * limit * diagonal[i] * diagonal[j as usize] && j as usize != i
            };
            let (group, count) = groups(&a, strong);
            let top = top_eigenvalue(&a, &inv);
            if count * 10 > n * 9 || count == 0 {
                // Nothing left to merge: only values that barely touch each other remain.
                break;
            }
            let omega = 4.0 / 3.0 / top.max(1e-300);
            let up = Csr::from_rows(n, |range, out| {
                let mut row = Vec::new();
                for i in range {
                    row.clear();
                    // Weak ties move onto the diagonal, so a constant still passes through exactly.
                    let weak: f64 = a
                        .row(i)
                        .filter(|&(j, v)| j as usize != i && !strong(i, j, v))
                        .map(|e| e.1)
                        .sum();
                    let step = omega * inv[i];
                    if group[i] != u32::MAX {
                        row.push((group[i], 1.0 - step * (diagonal[i] + weak)));
                        let near = a
                            .row(i)
                            .filter(|&(j, v)| strong(i, j, v) && group[j as usize] != u32::MAX);
                        row.extend(near.map(|(j, v)| (group[j as usize], -step * v)));
                    }
                    push_row(&mut row, out);
                }
            });
            let down = up.transposed(count);
            let next = down.times(&a.times(&up, count), count);
            levels.push(Level {
                a: a.short(),
                inv: inv.iter().map(|&v| v as f32).collect(),
                top: top as f32,
                down: down.short(),
                up: up.short(),
            });
            a = next;
        }
        control.check()?;
        let coarse = a.rows();
        let dense = if coarse <= 4 * DENSE {
            factorise(&a)
        } else {
            // shortcut: thousands of separate pieces are only smoothed here, worth a sparse
            // factorisation if a board ever needs many iterations because of it.
            a.diagonal()
        };
        Ok(Self { levels, dense, coarse })
    }

    fn solve_coarse(&self, b: &mut [f32]) {
        let n = self.coarse;
        if self.dense.len() < n * n {
            b.iter_mut()
                .zip(&self.dense)
                .for_each(|(b, d)| *b = if *d > 0.0 { *b / *d as f32 } else { 0.0 });
            return;
        }
        let l = &self.dense;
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

    /// One pass down and up: `b` in, an approximate solution out.
    fn cycle(&self, depth: usize, mut b: Vec<f32>) -> Vec<f32> {
        let Some(level) = self.levels.get(depth) else {
            self.solve_coarse(&mut b);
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

    fn apply(&self, r: &[f64]) -> Vec<f64> {
        // Scaled so that short numbers never run out of range.
        let size = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if size == 0.0 {
            return vec![0.0; r.len()];
        }
        let x = self.cycle(0, r.iter().map(|v| (v / size) as f32).collect());
        x.iter().map(|&v| v as f64 * size).collect()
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

impl Level {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn multiply(a: &Csr<f64>, x: &[f64]) -> Vec<f64> {
        let mut y = vec![0.0; a.rows()];
        apply(a, x, &mut y, |_, v| v);
        y
    }

    /// A square plate with one corner held at zero.
    fn plate(n: usize) -> Csr<f64> {
        let at = |i: usize, j: usize| (j * n + i) as u32;
        let mut e = vec![(0, 0, 1.0)];
        let mut tie = |a: u32, b: u32, g: f64| e.extend([(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)]);
        for j in 0..n {
            for i in 0..n {
                if i + 1 < n {
                    tie(at(i, j), at(i + 1, j), 1.0);
                }
                if j + 1 < n {
                    tie(at(i, j), at(i, j + 1), 1.0);
                }
            }
        }
        Csr::from_entries(n * n, &e)
    }

    #[test]
    fn large_sets_solve_in_few_steps() {
        let mut steps = vec![];
        for n in [60, 240] {
            let a = plate(n);
            let grid = Multigrid::new(&a, &Control::default()).unwrap();
            let exact: Vec<f64> = (0..n * n).map(|i| ((i * 7919) % 1000) as f64).collect();
            let b = multiply(&a, &exact);
            let mut x = vec![0.0; n * n];
            let done = solve(&a, &grid, &b, &mut x, 1e-10, 0.0, &Control::default()).unwrap();
            let worst = x.iter().zip(&exact).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(worst < 1e-4, "{worst}");
            steps.push(done.steps);
        }
        // Sixteen times the size may not take much longer to settle.
        assert!(steps[1] < 40 && steps[1] < steps[0] + 12, "{steps:?}");
    }

    #[test]
    fn values_tied_to_nothing_are_harmless() {
        let n = 1000;
        let mut e: Vec<_> = (0..n).map(|i| (i, i, 2.0)).collect();
        e.push((3, 4, -1.0));
        e.push((4, 3, -1.0));
        let a = Csr::from_entries(n as usize, &e);
        let grid = Multigrid::new(&a, &Control::default()).unwrap();
        let mut x = vec![0.0; n as usize];
        solve(
            &a,
            &grid,
            &vec![1.0; n as usize],
            &mut x,
            1e-10,
            0.0,
            &Control::default(),
        )
        .unwrap();
        assert!((x[0] - 0.5).abs() < 1e-9 && (x[3] - 1.0).abs() < 1e-9);
    }
}

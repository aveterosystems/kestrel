//! What all currents on a grid induce in each other, quickly.
//!
//! On a grid what one square does to another depends only on how far apart they are, so the sum over all of them is a
//! convolution, and the fast Fourier transform does that in a moment (A. C. Yücel and others, "VoxHenry: FFT-accelerated
//! inductance extraction for voxelized geometries", IEEE Trans. Microw. Theory Techn. 66, 2018).

use std::sync::Arc;

use rayon::prelude::*;
use rustfft::{Fft, FftPlanner, num_complex::Complex};

use super::kernel::{MEAN_DISTANCE, squares, tubes};

/// Two currents in one: along the rows and along the columns, or in two sets of upright pieces.
pub(super) type Pair = Complex<f64>;

/// A grid of squares on several levels.
#[derive(Clone, Debug)]
pub(super) struct Grid {
    pub columns: usize,
    pub rows: usize,
    /// Of a square, in metres.
    pub side: f64,
    /// How deep each level lies, in metres.
    pub depths: Vec<f64>,
}

/// The transformed kernels of a grid.
pub(super) struct Induction {
    grid: Grid,
    /// Columns and rows with the room that keeps the two ends apart.
    size: [usize; 2],
    ways: [[Arc<dyn Fft<f64>>; 2]; 2],
    /// Of every two levels, the first one first.
    flat: Vec<Vec<f64>>,
    upright: Vec<f64>,
    /// Kept from one use to the next, as making them anew takes as long as the sums.
    benches: Vec<Bench>,
}

/// Room to work in, twice: as it lies, and with rows and columns swapped.
struct Bench {
    lying: Vec<Pair>,
    turned: Vec<Pair>,
    scratch: Vec<Pair>,
}

impl Induction {
    /// `upright` is the height of the pieces between a part and the board.
    pub(super) fn new(grid: Grid, upright: f64) -> Self {
        let size = [grid.columns, grid.rows].map(roomy);
        let mut planner = FftPlanner::new();
        let ways = size.map(|n| [planner.plan_fft_forward(n), planner.plan_fft_inverse(n)]);
        let whole = size[0] * size[1];
        let scratch = ways.iter().flatten().map(|way| way.get_inplace_scratch_len()).max();
        let bench = || Bench {
            lying: vec![Pair::default(); whole],
            turned: vec![Pair::default(); whole],
            scratch: vec![Pair::default(); scratch.unwrap_or(0)],
        };
        let (side, levels) = (grid.side, grid.depths.len());
        let mut new = Self {
            benches: (0..levels).map(|_| bench()).collect(),
            grid,
            size,
            ways,
            flat: vec![],
            upright: vec![],
        };
        let pairs: Vec<(usize, usize)> = (0..levels).flat_map(|a| (a..levels).map(move |b| (a, b))).collect();
        let flat = pairs.par_iter().map(|&(a, b)| {
            let deep = (new.grid.depths[a] - new.grid.depths[b]) / side;
            new.transformed(|x, y| squares([x, y, deep], side))
        });
        let flat = flat.collect();
        let upright = new.transformed(|x, y| {
            let apart = x.hypot(y).max(MEAN_DISTANCE) * side;
            tubes([0.0, upright], [0.0, upright], apart)
        });
        (new.flat, new.upright) = (flat, upright);
        new
    }

    /// Turns the currents in all squares of every level into the flux through them.
    pub(super) fn flat(&mut self, all: &mut [Vec<Pair>]) {
        let Self {
            grid,
            size,
            ways,
            flat,
            benches,
            ..
        } = self;
        let (levels, columns) = (all.len(), grid.columns);
        let pairs = benches.par_iter_mut().zip(&*all);
        pairs.for_each(|(bench, level)| bench.forward(level, columns, *size, ways));
        // The sum for each level goes where its currents lay, as only the turned ones are still needed.
        let (mut sums, currents): (Vec<_>, Vec<_>) = benches
            .iter_mut()
            .map(|b| ((&mut b.lying, &mut b.scratch), &mut b.turned))
            .unzip();
        sums.par_iter_mut().enumerate().for_each(|(to, (sum, _))| {
            sum.fill(Pair::default());
            for (from, current) in currents.iter().enumerate() {
                let (a, b) = (from.min(to), from.max(to));
                let kernel = &flat[a * levels - a * (a + 1) / 2 + b];
                for ((sum, current), k) in sum.iter_mut().zip(current.iter()).zip(kernel) {
                    *sum += current * k;
                }
            }
        });
        drop((sums, currents));
        let pairs = benches.par_iter_mut().zip(all);
        pairs.for_each(|(bench, level)| bench.back(level, columns, *size, ways));
    }

    /// The same for the upright pieces under parts.
    pub(super) fn upright(&mut self, all: &mut [Pair]) {
        let Some(bench) = self.benches.first_mut() else { return };
        bench.forward(all, self.grid.columns, self.size, &self.ways);
        let spectrum = bench.turned.iter().zip(&self.upright);
        bench
            .lying
            .iter_mut()
            .zip(spectrum)
            .for_each(|(to, (v, k))| *to = v * k);
        bench.back(all, self.grid.columns, self.size, &self.ways);
    }

    /// The transform of a kernel, which is the same to all sides, so that its transform is real.
    fn transformed(&self, kernel: impl Fn(f64, f64) -> f64) -> Vec<f64> {
        let [columns, rows] = self.size;
        let away = |i: usize, n: usize| i.min(n - i) as f64;
        let mut all: Vec<Pair> = Vec::with_capacity(columns * rows);
        // Both halves are alike, and the kernel takes longer than the copy.
        for row in 0..rows {
            if row > rows / 2 {
                all.extend_from_within((rows - row) * columns..(rows - row + 1) * columns);
                continue;
            }
            let first = all.len();
            for column in 0..columns {
                all.push(match column > columns / 2 {
                    true => all[first + columns - column],
                    false => kernel(away(column, columns), away(row, rows)).into(),
                });
            }
        }
        self.ways[0][0].process(&mut all);
        let mut turned = vec![Pair::default(); all.len()];
        turn(&all, columns, &mut turned, rows);
        self.ways[1][0].process(&mut turned);
        let whole = (columns * rows) as f64;
        turned.into_iter().map(|v| v.re / whole).collect()
    }
}

impl Bench {
    /// From one level to its transform, which is left turned.
    fn forward(&mut self, level: &[Pair], columns: usize, size: [usize; 2], ways: &[[Arc<dyn Fft<f64>>; 2]; 2]) {
        // What is below the grid is empty, and so is its transform.
        let used = &mut self.lying[..level.len() / columns * size[0]];
        used.fill(Pair::default());
        for (to, from) in used.chunks_mut(size[0]).zip(level.chunks(columns)) {
            to[..columns].copy_from_slice(from);
        }
        ways[0][0].process_with_scratch(used, &mut self.scratch);
        self.turned.fill(Pair::default());
        turn(used, size[0], &mut self.turned, size[1]);
        ways[1][0].process_with_scratch(&mut self.turned, &mut self.scratch);
    }

    /// From a turned transform, in the place of the level, back to the level.
    fn back(&mut self, level: &mut [Pair], columns: usize, size: [usize; 2], ways: &[[Arc<dyn Fft<f64>>; 2]; 2]) {
        ways[1][1].process_with_scratch(&mut self.lying, &mut self.scratch);
        turn(&self.lying, size[1], &mut self.turned, size[0]);
        let used = &mut self.turned[..level.len() / columns * size[0]];
        ways[0][1].process_with_scratch(used, &mut self.scratch);
        for (to, from) in level.chunks_mut(columns).zip(used.chunks(size[0])) {
            to.copy_from_slice(&from[..columns]);
        }
    }
}

/// Swaps rows and columns. Each row of `to` has room for `wide`.
fn turn(from: &[Pair], columns: usize, to: &mut [Pair], wide: usize) {
    /// Blocks of this many stay in the fast memory of the processor.
    const BLOCK: usize = 32;
    let rows = from.len() / columns;
    for top in (0..rows).step_by(BLOCK) {
        for left in (0..columns).step_by(BLOCK) {
            for row in top..(top + BLOCK).min(rows) {
                for column in left..(left + BLOCK).min(columns) {
                    to[column * wide + row] = from[row * columns + column];
                }
            }
        }
    }
}

/// The next length with room for twice as many that is quick to transform.
fn roomy(count: usize) -> usize {
    let is_quick = |n: &usize| {
        let mut left = *n;
        for factor in [2, 3, 5] {
            while left.is_multiple_of(factor) {
                left /= factor;
            }
        }
        left == 1
    };
    (2 * count.max(1)..).find(is_quick).unwrap_or(2 * count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quick_way_gives_the_plain_sum() {
        let grid = Grid {
            columns: 7,
            rows: 5,
            side: 1e-4,
            depths: vec![0.0, 2e-4, 1.5e-3],
        };
        let current = |level: usize, i: usize| {
            let n = (level * 35 + i) as f64;
            Pair::new((n * 1.7).sin(), (n * 0.9).cos())
        };
        let currents: Vec<Vec<Pair>> = (0..3).map(|l| (0..35).map(|i| current(l, i)).collect()).collect();
        let mut found = currents.clone();
        Induction::new(grid.clone(), 2e-4).flat(&mut found);
        for (to, found) in found.iter().enumerate() {
            for (i, found) in found.iter().enumerate() {
                let mut plain = Pair::default();
                for (from, level) in currents.iter().enumerate() {
                    for (j, current) in level.iter().enumerate() {
                        let away = |a: usize, b: usize| a as f64 - b as f64;
                        let deep = (grid.depths[to] - grid.depths[from]) / grid.side;
                        plain += current * squares([away(i % 7, j % 7), away(i / 7, j / 7), deep], grid.side);
                    }
                }
                assert!((plain - found).norm() < 1e-12 * 1e-4, "{to} {i}: {plain} {found}");
            }
        }
    }
}

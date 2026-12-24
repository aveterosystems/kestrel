//! How wrong an answer on a mesh is, and which squares to split for a better one.

use std::collections::HashSet;

use rayon::prelude::*;

use super::{Cell, Key, Sheet, slope};

/// The error measured from slopes comes out a little below half the true one at worst, on the exact
/// cases.
pub(crate) const CAUTION: f64 = 2.5;

impl Sheet {
    /// How far the slope inside each square is from a smoothed one, squared and summed over its
    /// copper. The smoothed slope is closer to the truth, so this measures the error (Zienkiewicz
    /// and Zhu, 1987).
    pub(crate) fn roughness(&self, nodes: &[f64]) -> Vec<f64> {
        let mut slopes = vec![[0.0; 2]; self.nodes()];
        let mut weight = vec![0.0; self.nodes()];
        for c in &self.cells {
            let sq = self.square(c);
            let mid = [c.moments[1] / c.moments[0], c.moments[2] / c.moments[0]];
            let g = slope(c.nodes.map(|n| nodes[n as usize]), mid).map(|g| g / sq.side);
            let w = c.moments[0] * sq.side * sq.side;
            for &n in &c.nodes {
                weight[n as usize] += w;
                (0..2).for_each(|k| slopes[n as usize][k] += w * g[k]);
            }
        }
        let (mut free, mut share) = (vec![[0.0; 2]; self.free], vec![0.0; self.free]);
        for n in 0..self.nodes() {
            // Corners carried on from elsewhere have nothing of their own to add.
            let ties = self.ties(n as u32);
            for &(i, w) in ties.iter().filter(|_| ties.iter().all(|t| t.1 > 0.0)) {
                let i = i as usize;
                share[i] += w * weight[n];
                (0..2).for_each(|k| free[i][k] += w * slopes[n][k]);
            }
        }
        for (f, s) in free.iter_mut().zip(&share).filter(|(_, s)| **s > 0.0) {
            *f = f.map(|v| v / s);
        }
        let smooth = [0, 1].map(|k| self.spread_out(&free.iter().map(|f| f[k]).collect::<Vec<_>>()));
        let one = |c: &Cell| {
            let v = c.nodes.map(|n| nodes[n as usize]);
            let side = self.square(c).side;
            let mut gap = 0.0;
            for (j, &n) in c.nodes.iter().enumerate() {
                let g = slope(v, [(j & 1) as f64, (j >> 1) as f64]);
                (0..2).for_each(|k| gap += (g[k] / side - smooth[k][n as usize]).powi(2));
            }
            gap / 4.0 * c.moments[0] * side * side
        };
        self.cells.iter().map(one).collect()
    }
}

/// The squares that hold most of the error, for each of some meshes, and those inside them that
/// should be split as well. Each mesh comes with its errors and its smallest side.
pub(crate) fn worst_squares(sheets: &[(&Sheet, &[f64], f64)]) -> Vec<HashSet<Key>> {
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    for (s, (_, errors, _)) in sheets.iter().enumerate() {
        all.extend(errors.iter().enumerate().map(|(i, &e)| (e, s, i)));
    }
    all.par_sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let total: f64 = all.iter().map(|e| e.0).sum();
    let (mut sum, mut most) = (0.0, 0);
    while most < all.len() && sum < 0.8 * total && all[most].0 > 0.0 {
        sum += all[most].0;
        most += 1;
    }
    let mut out = vec![HashSet::new(); sheets.len()];
    let Some(least) = most.checked_sub(1).map(|i| all[i].0) else {
        return out;
    };
    for &(e, s, i) in &all[..most] {
        let (sheet, _, finest) = sheets[s];
        let cell = &sheet.cells[i];
        // Halving a square divides its error by about four, so the worst are split several times
        // at once.
        let times = 1 + ((e / least).log2() / 2.0) as u32;
        let room = (sheet.square(cell).side / finest).log2().max(0.0) as u32;
        cell.key.mark_deep(times.min(room).min(5), &mut out[s]);
    }
    out
}

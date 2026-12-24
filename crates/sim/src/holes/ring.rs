//! Tying the copper around a hole to the hole itself.

use std::collections::HashMap;
use std::f64::consts::TAU;

use super::Hole;
use crate::equations::Entry;
use crate::mesh::{Cell, Sheet, Xy, corner_weights};

/// The drop left in tying a ring of copper to its hole, in squares. Far below any real error.
const RING: f64 = 1e-4;

/// Ties the copper around a hole to the hole's own value (`u32::MAX`), for 1 S per square. `None`
/// when no copper touches it. `crowd` is how many holes share its square.
pub(crate) fn ring_ties(sheet: &Sheet, first: usize, hole: &Hole, crowd: f64) -> Option<Vec<Entry>> {
    let wall = hole.drill / 2.0;
    let far = hole.circle();
    if far > wall * 1.03
        && let Some((true, patch)) = ring_at(sheet, first, hole, crowd, [wall, far])
    {
        return Some(patch.sorted());
    }
    // Hardly a pad of its own on this layer: only copper that reaches the wall counts.
    let near = if far > wall { (wall + far) / 2.0 } else { f64::MAX }.min(wall * 1.02);
    ring_at(sheet, first, hole, crowd, [near; 2]).map(|(_, patch)| patch.sorted())
}

/// Ties the copper on the outer of two circles to the hole, through solid copper from the inner one
/// on. Also says whether there is copper all the way round.
fn ring_at(sheet: &Sheet, first: usize, hole: &Hole, crowd: f64, [inner, outer]: [f64; 2]) -> Option<(bool, Patch)> {
    let probe = hole.points(outer, 12);
    let sides = probe
        .iter()
        .filter_map(|(p, _)| sheet.find(*p))
        .map(|i| sheet.square(&sheet.cells[i]).side);
    let least = sides.fold(f64::MAX, f64::min);
    if least == f64::MAX {
        return None;
    }
    let n = ((TAU * outer / least * 2.0).ceil() as usize).clamp(12, 256);
    let points = hole.points(outer, n);
    let found: Vec<_> = points
        .iter()
        .filter_map(|(p, w)| Some((sheet.find(*p)?, *p, *w)))
        .collect();
    // A square larger than the ring cannot show the squeeze around it. What it misses is known:
    // its value stands for a ring at about a quarter of its side (Peaceman, 1978: 0.2 for one
    // hole alone, and 0.27 for an even array).
    let missed = (0.24 * least / crowd.sqrt() / outer).ln().max(0.0);
    // The whole ring conducts like this many squares side by side.
    let total = TAU / ((outer / inner).ln() + missed + RING * TAU);
    let mut patch = Patch::default();
    for (i, p, w) in &found {
        let cell = &sheet.cells[*i];
        let mut sum = reading(sheet, first, cell, sheet.square(cell).local(*p));
        sum.push((u32::MAX, -1.0));
        patch.tie(&sum, total * w);
    }
    Some((found.len() == points.len(), patch))
}

/// The value at a place inside a cell, as a weighted sum of free values.
fn reading(sheet: &Sheet, first: usize, cell: &Cell, local: Xy) -> Vec<(u32, f64)> {
    let mut out: Vec<(u32, f64)> = Vec::with_capacity(8);
    for (&node, w) in cell.nodes.iter().zip(corner_weights(local)) {
        for &(i, share) in sheet.ties(node) {
            let i = i + first as u32;
            match out.iter_mut().find(|e| e.0 == i) {
                Some(e) => e.1 += w * share,
                None => out.push((i, w * share)),
            }
        }
    }
    out
}

/// Sums small matrices over the same few values before they go to the large one.
#[derive(Default)]
struct Patch {
    entries: HashMap<(u32, u32), f64>,
}

impl Patch {
    /// Adds a tie of strength `g` across a weighted sum of values.
    fn tie(&mut self, sum: &[(u32, f64)], g: f64) {
        for &(i, a) in sum {
            for &(j, b) in sum {
                *self.entries.entry((i, j)).or_default() += g * a * b;
            }
        }
    }

    fn sorted(self) -> Vec<Entry> {
        let mut out: Vec<_> = self.entries.into_iter().map(|((i, j), g)| (i, j, g)).collect();
        out.sort_unstable_by_key(|e| (e.0, e.1));
        out
    }
}

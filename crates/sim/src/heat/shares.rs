//! Sharing out areas and heat among the values around them.

use crate::copper::Outlines;
use crate::mesh::{Clip, Sheet, Xy, corner_weights, quadrature_or_full};

/// Square metres of some copper, or of the whole mesh, that belong to each free value.
pub(super) fn areas(sheet: &Sheet, rings: Option<&Outlines>) -> Vec<f64> {
    let mut out = vec![0.0; sheet.free];
    let mut take = |i: usize, clip: Option<&Clip>| {
        let cell = &sheet.cells[i];
        let sq = sheet.square(cell);
        let mut own = [0.0; 4];
        for (p, w) in quadrature_or_full(clip, sq) {
            let n = corner_weights(p);
            (0..4).for_each(|a| own[a] += w * n[a]);
        }
        for (&n, own) in cell.nodes.iter().zip(own) {
            for (j, w) in shares(sheet, n) {
                out[j as usize] += w * own * (sq.side * 1e-9).powi(2);
            }
        }
    };
    match rings {
        Some(rings) => sheet.overlay(rings, take),
        None => (0..sheet.cells.len()).for_each(|i| take(i, sheet.cells[i].clip.as_deref())),
    }
    out
}

/// The free values a corner belongs to, by shares that are never below zero.
fn shares(sheet: &Sheet, node: u32) -> Vec<(u32, f64)> {
    let ties = sheet.ties(node);
    let total: f64 = ties.iter().map(|t| t.1.max(0.0)).sum();
    ties.iter()
        .filter(|t| t.1 > 0.0)
        .map(|&(i, w)| (i, w / total))
        .collect()
}

/// Shares of a place inside a square among the free values around it.
pub(super) fn spread(sheet: &Sheet, nodes: [u32; 4], local: Xy) -> Vec<(u32, f64)> {
    let mut out: Vec<(u32, f64)> = Vec::with_capacity(8);
    let local = local.map(|v| v.clamp(0.0, 1.0));
    for (n, w) in nodes.into_iter().zip(corner_weights(local)).filter(|(_, w)| *w > 0.0) {
        for (i, s) in shares(sheet, n) {
            match out.iter_mut().find(|e| e.0 == i) {
                Some(e) => e.1 += w * s,
                None => out.push((i, w * s)),
            }
        }
    }
    out
}

/// The same for a place on the board. Just outside its edge, the nearest square answers.
pub(super) fn spread_at(sheet: &Sheet, at: Xy) -> Vec<(u32, f64)> {
    let Some(cell) = sheet.near(at).map(|i| &sheet.cells[i]) else {
        return vec![];
    };
    spread(sheet, cell.nodes, sheet.square(cell).local(at))
}

/// Adds up shares of the same value.
pub(super) fn merge(shares: &mut Vec<(u32, f64)>) {
    shares.sort_unstable_by_key(|s| s.0);
    shares.dedup_by(|b, a| {
        let same = a.0 == b.0;
        if same {
            a.1 += b.1;
        }
        same
    });
}

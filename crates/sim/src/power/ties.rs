//! Ties between the values of copper, pads and parts.

use super::NOTHING;
use super::contacts::Contact;
use crate::equations::Entry;
use crate::mesh::{Sheet, Xy, corner_weights, quadrature_or_full};

/// Ties around one place: copper around a hole, a pad and its joint, or a pin inside a part.
pub(super) struct Tie {
    /// A place in [`Stack::copper`], and where on it.
    pub layer: usize,
    pub at: Xy,
    /// Whether the entries are for a sheet of 1 S per square, still to be scaled by the copper's own.
    pub copper: bool,
    pub entries: Vec<Entry>,
}

/// Two values with a resistance between them.
pub(super) fn resistor(out: &mut Vec<Entry>, a: usize, b: usize, ohms: f64) {
    let (a, b, g) = (a as u32, b as u32, 1.0 / ohms.max(NOTHING));
    out.extend([(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)]);
}

/// Ties the copper under a pad to the pad's own value through the solder.
pub(super) fn pad_ties(sheet: &Sheet, first: usize, c: &Contact, joint: f64) -> Vec<Entry> {
    let node = c.node as u32;
    let mut out = Vec::new();
    let mut whole = 0.0;
    sheet.overlay(&c.outlines, |i, clip| {
        let cell = &sheet.cells[i];
        let sq = sheet.square(cell);
        let (mut among, mut own) = ([[0.0; 4]; 4], [0.0; 4]);
        for (p, w) in quadrature_or_full(clip, sq) {
            if !sheet.alone(i) && !cell.holds(sq, p) {
                continue;
            }
            let g = w * (sq.side * 1e-9).powi(2) / joint;
            let n = corner_weights(p);
            whole += g;
            for a in 0..4 {
                own[a] += g * n[a];
                (0..4).for_each(|b| among[a][b] += g * n[a] * n[b]);
            }
        }
        for (&n, own) in cell.nodes.iter().zip(own) {
            for &(i, w) in sheet.ties(n) {
                let i = i + first as u32;
                out.extend([(i, node, -w * own), (node, i, -w * own)]);
            }
        }
        sheet.scatter(&cell.nodes, &among, |i, j, v| {
            out.push((i + first as u32, j + first as u32, v))
        });
    });
    out.push((node, node, whole));
    out
}

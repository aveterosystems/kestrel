//! Cutting edges into short panels, finer towards the corners of the copper.

use super::place::Spot;
use super::shape::{Corner, Edge, Shape};

/// The shortest panel worth having at a corner, as a share of the copper's thickness.
pub(super) const CORNER: f64 = 0.02;
/// Length of a panel as a share of its distance to the nearest corner, on the usual grid.
const GROWTH: f64 = 0.45;

/// A short piece of an edge with an even charge on it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Panel {
    pub from: Spot,
    pub middle: Spot,
    /// Unit vector along it. Its left side is the outside of the copper.
    pub along: Spot,
    pub length: f64,
    /// Which edge of the shape it is part of.
    pub edge: usize,
    /// Whether it touches the start and the end of its edge.
    pub ends: [bool; 2],
}

/// `fineness` 1 is the usual grid, and 2 halves every panel.
pub(super) fn panels(shape: &Shape, fineness: f64) -> Vec<Panel> {
    let mut out = Vec::new();
    for (i, edge) in shape.edges.iter().enumerate() {
        let cuts = cuts(edge, &shape.corners, fineness);
        let last = cuts.len() - 2;
        let (dx, dy) = (edge.to[0] - edge.from[0], edge.to[1] - edge.from[1]);
        let length = dx.hypot(dy);
        let along = [dx / length, dy / length];
        let at = |s: f64| [edge.from[0] + along[0] * s, edge.from[1] + along[1] * s];
        out.extend(cuts.windows(2).enumerate().map(|(k, w)| Panel {
            from: at(w[0]),
            middle: at((w[0] + w[1]) / 2.0),
            along,
            length: w[1] - w[0],
            edge: i,
            ends: [k == 0, k == last],
        }));
    }
    out
}

/// Where to cut an edge, as distances from its start, both ends included.
fn cuts(edge: &Edge, corners: &[Corner], fineness: f64) -> Vec<f64> {
    let (dx, dy) = (edge.to[0] - edge.from[0], edge.to[1] - edge.from[1]);
    let length = dx.hypot(dy);
    let size = |s: f64| {
        let at = [edge.from[0] + dx * s / length, edge.from[1] + dy * s / length];
        let far = |c: &Corner| (at[0] - c.at[0]).hypot(at[1] - c.at[1]) + c.detail;
        GROWTH / fineness * corners.iter().map(far).fold(f64::INFINITY, f64::min)
    };
    // How many panels fit between the start and each step, with steps far shorter than a panel.
    let mut steps = vec![(0.0, 0.0)];
    let (mut s, mut count) = (0.0, 0.0);
    while s < length {
        let step = (size(s) * 0.1).max(length * 1e-6).min(length - s);
        count += step / size(s + step / 2.0);
        s = if step >= length - s { length } else { s + step };
        steps.push((s, count));
    }
    let panels = count.ceil().max(1.0);
    let mut out = vec![0.0];
    let mut i = 0;
    for k in 1..panels as usize {
        let want = count * k as f64 / panels;
        while steps[i + 1].1 < want {
            i += 1;
        }
        let ((s0, c0), (s1, c1)) = (steps[i], steps[i + 1]);
        out.push(s0 + (s1 - s0) * (want - c0) / (c1 - c0));
    }
    out.push(length);
    out
}

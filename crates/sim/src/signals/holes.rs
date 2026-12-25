//! Every plated hole of a board: its vias, and the pads that go through.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, NetId, Nm, PadKind, Point};

use crate::copper::pad_centre;

/// Of the plating in a hole, in metres. IPC-6012 class 2 averages this.
const PLATING: f64 = 20e-6;

/// A hole that joins layers.
pub struct Hole {
    pub at: Point,
    /// Of the outside of its barrel, in metres.
    pub radius: f64,
    /// Of its pad, in nanometres.
    pub ring: f64,
    /// Its first and its last copper layer, counted from the top.
    pub span: [usize; 2],
}

/// By their net.
pub fn holes(board: &Board, copper: &[LayerId]) -> HashMap<NetId, Vec<Hole>> {
    let place = |layer| copper.iter().position(|&c| c == layer).unwrap_or(0);
    let mut holes: HashMap<NetId, Vec<Hole>> = HashMap::new();
    for via in board.vias.iter() {
        holes.entry(via.net).or_default().push(Hole {
            at: via.at,
            radius: outside(via.drill),
            ring: via.size as f64 / 2.0,
            span: [place(via.span.0), place(via.span.1)],
        });
    }
    for part in board.footprints.iter() {
        for pad in part.pads.iter().filter(|p| p.kind == PadKind::Through) {
            let Some((wide, high)) = pad.drill else { continue };
            holes.entry(pad.net).or_default().push(Hole {
                at: pad_centre(part, pad),
                radius: outside(wide.min(high)),
                ring: pad.size.0.min(pad.size.1) as f64 / 2.0,
                span: [0, copper.len().saturating_sub(1)],
            });
        }
    }
    holes
}

/// The outer radius of the barrel in a hole, in metres. The drill is the finished hole, as in KiCad.
pub fn outside(drill: Nm) -> f64 {
    drill as f64 / 2.0 * 1e-9 + PLATING
}

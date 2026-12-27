//! The plainest drawing: every part by itself, with a flag on each of its pins.
//!
//! It's what is left when a better drawing would not hold, as it is sure to join what was asked for.

use std::sync::Arc;

use ecad_model::Point;

use crate::circuit::{Circuit, Piece};
use crate::patch::{Patch, Placed};
use crate::squares::{Area, Cell, Way};
use crate::symbols::{Flag, Mark, SUPPLY_LABEL, Turn, outlines};

/// One patch for each part.
pub(crate) fn patches(circuit: &Circuit) -> Vec<Patch> {
    let pieces = circuit.pieces.iter().enumerate();
    pieces.map(|(n, piece)| patch(circuit, n, piece)).collect()
}

fn patch(circuit: &Circuit, n: usize, piece: &Piece) -> Patch {
    let texts = [&*piece.texts[0], &*piece.texts[1]];
    let mut all = outlines(&piece.def, piece.unit, piece.body, texts, &[Turn::default()]);
    let outline = Arc::new(all.swap_remove(0));
    let mut marks: Vec<Mark> = Vec::new();
    let mut seen: Vec<Point> = Vec::new();
    let mut solid = outline.solid.clone();
    for (pin, at) in std::iter::zip(&piece.pins, &outline.pins) {
        let Some(net) = pin.net.filter(|_| !seen.contains(&at.at)) else {
            continue;
        };
        seen.push(at.at);
        let (name, flag) = (&circuit.nets[net].name, &circuit.nets[net].flag);
        // At the side the symbols of neighbouring pins would lie on each other.
        let is_label = !flag.ways().contains(&at.way);
        let flag = if is_label { &SUPPLY_LABEL } else { flag };
        let way = best_way(flag, at.way);
        let mark = Mark {
            net,
            at: at.at,
            way,
            is_label,
        };
        solid.extend(flag.rooms(name, mark.at, way).into_iter().map(Area::under));
        marks.push(mark);
    }
    Patch {
        symbols: vec![Placed {
            piece: n,
            at: Cell::default(),
            outline,
        }],
        marks,
        solid,
        ..Patch::default()
    }
}

/// The way a flag reaches from a pin: on from it if it can.
pub(crate) fn best_way(flag: &Flag, way: Way) -> Way {
    let ways = flag.ways();
    if ways.contains(&way) { way } else { ways[0] }
}

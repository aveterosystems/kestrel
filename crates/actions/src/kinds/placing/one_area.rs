//! The pads of each supply, turned towards each other so that one piece of copper can join them.

use std::collections::BTreeMap;

use ecad_model::{Board, NetId};
use ecad_place::{Need, PadRef, Wish};

/// In millimetres of wire for each millimetre of the copper between the pads.
const JOINED: f64 = 0.5;
/// A supply with more pads than this has a layer of its own, or goes from part to part.
const MOST: usize = 60;

/// A wish for each of some nets that carry current.
pub(super) fn one_area(board: &Board, carrying: &[NetId]) -> Vec<Wish> {
    let mut pads: BTreeMap<NetId, Vec<PadRef>> = BTreeMap::new();
    for (part, footprint) in (0..).zip(board.footprints.iter()) {
        for (pad, own) in (0..).zip(&footprint.pads) {
            if carrying.contains(&own.net) {
                pads.entry(own.net).or_default().push(PadRef { part, pad });
            }
        }
    }
    let joined = pads.into_values().filter(|pads| (2..=MOST).contains(&pads.len()));
    let wish = |pads| Wish {
        need: Need::OneArea(pads),
        weight: JOINED,
    };
    joined.map(wish).collect()
}

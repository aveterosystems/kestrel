//! Nets that differ, pad by pad.
//!
//! Ported from KiCad: pcbnew/drc/drc_test_provider_schematic_parity.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{Board, Footprint, Pad, PadKind};

use super::{Change, Part, PartPin};

pub(super) fn check(part: &Part, footprint: &Footprint, board: &Board, changes: &mut Vec<Change>) {
    let pins: HashMap<&str, &PartPin> = part.pins.iter().map(|p| (&*p.number, p)).collect();
    for (place, pad) in footprint.pads.iter().enumerate() {
        if !can_join(pad, board) {
            continue;
        }
        let own = net_of(pad, board);
        let pin = pins.get(&*pad.number);
        if !pin.map_or(own.is_empty(), |pin| fits(own, pin)) {
            let net = pin.map(|p| p.net.clone()).filter(|n| !n.is_empty());
            changes.push(Change::MoveToNet { pad: place, net });
        }
    }
    let numbers: HashSet<&str> = footprint.pads.iter().map(|p| &*p.number).collect();
    for pin in part.pins.iter().filter(|p| !numbers.contains(&*p.number)) {
        changes.push(Change::MissingPad {
            number: pin.number.clone(),
            net: pin.net.clone(),
        });
    }
}

/// The name of the net a pad is on, or nothing.
pub(super) fn net_of<'b>(pad: &Pad, board: &'b Board) -> &'b str {
    board.nets.get(pad.net.0 as usize).map_or("", |n| &n.name)
}

/// Whether a pad stands for a pin at all: bare holes and openings in the paste do not.
pub fn can_join(pad: &Pad, board: &Board) -> bool {
    pad.kind != PadKind::Unplated && board.copper().any(|l| pad.layers.contains(l))
}

/// Whether a pad on this net is where its pin asks for. Pads that share an unconnected pin each
/// have a net of their own, whose name goes on after that of the pin.
fn fits(own: &str, pin: &PartPin) -> bool {
    let net: &Arc<str> = &pin.net;
    let rest = own.strip_prefix(&**net).filter(|_| !net.is_empty());
    own == &**net || rest.is_some_and(|r| own.starts_with("unconnected-") || (pin.no_connect && r.starts_with('_')))
}

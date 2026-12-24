//! Where the solder mask leaves things bare.
//!
//! Ported from `GetSolderMaskExpansion` in KiCad's `pcbnew/pad.cpp` and `pcbnew/pcb_track.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Board, LayerId, LayerKind, Nm, PadKind, Side, Via};
use ecad_rules::{Constraint, Item, Rules};

use super::is_flashed;

/// The layers of solder mask that leave a via open.
pub(in crate::drc) fn openings(rules: &Rules, via: &Via) -> impl Iterator<Item = LayerId> {
    let (board, settings) = (rules.board(), rules.settings());
    let own = via.src.and_then(|src| settings.vias.get(&src));
    let tented = *own.unwrap_or(&settings.tented);
    let ends = [
        (Side::Top, tented.top, board.copper().next() == Some(via.span.0)),
        (Side::Bottom, tented.bottom, board.copper().last() == Some(via.span.1)),
    ];
    let open = ends.into_iter().filter(|(_, tented, reaches)| *reaches && !tented);
    open.filter_map(|(side, ..)| layer_of(board, LayerKind::Mask, side))
}

/// How much larger the opening for a pad or via is than its copper. It never takes more than there
/// is. The openings of drawings already have their margin in them.
pub(super) fn margin(rules: &Rules, item: Item, mask: LayerId) -> Nm {
    let asked = || rules.ask(Constraint::MaskExpansion, item, None, Some(mask));
    let smallest = match item {
        Item::Pad(_, p) if rules.board().copper().any(|l| p.layers.contains(l)) => p.size.0.min(p.size.1),
        Item::Via(v) => v.size,
        // A pad that is an opening alone has the size it is meant to have.
        _ => return 0,
    };
    asked().opt.unwrap_or(0).max(-smallest / 2)
}

/// An unplated hole that is as large as its pad.
pub(in crate::drc) fn has_no_copper(board: &Board, item: Item) -> bool {
    let all = board.copper().collect();
    let first = || board.copper().next().unwrap_or(LayerId(0));
    match item {
        Item::Pad(_, p) if p.kind == PadKind::Unplated => {
            let on = p.layers.iter().find(|&l| ecad_model::LayerSet::contains(all, l));
            !is_flashed(p, on.unwrap_or(first()), all)
        }
        _ => false,
    }
}

/// The layer of a kind on one side of a board. Any copper stands for all kinds of it.
pub(in crate::drc) fn layer_of(board: &Board, kind: LayerKind, side: Side) -> Option<LayerId> {
    let is_kind = |own: LayerKind| match kind {
        LayerKind::Copper(_) => matches!(own, LayerKind::Copper(_)),
        _ => own == kind,
    };
    let place = board.layers.iter().position(|l| is_kind(l.kind) && l.side == side)?;
    Some(LayerId(place as u8))
}

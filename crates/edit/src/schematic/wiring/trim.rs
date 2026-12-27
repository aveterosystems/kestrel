//! Taking out the piece of a wire that a part with two pins would short.
//!
//! Ported from KiCad's `eeschema/bus-wire-junction.cpp` (TrimWire).
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::*;

use super::index::Wiring;
use crate::schematic::contacts::is_on;
use crate::schematic::work::Work;

/// Takes out the piece of a wire between two places, unless that is the whole wire. The numbers of new pieces
/// join `made`.
pub(in crate::schematic) fn trim(work: &mut Work, from: Point, to: Point, made: &mut HashSet<u32>) {
    let mut wiring = Wiring::on(work);
    let both = wiring.through(from).into_iter().find(|&n| {
        let wire = wiring.wire(n);
        let is_whole = (wire.start == from && wire.end == to) || (wire.start == to && wire.end == from);
        wire.kind == WireKind::Wire && is_on(wire.start, wire.end, to) && !is_whole
    });
    if let Some(n) = both.filter(|_| from != to) {
        let piece = wiring.take_stretch(n, from, to);
        made.extend(piece.and_then(|piece| wiring.wire(piece).src));
    }
    wiring.finish();
}

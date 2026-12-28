//! Pins of chips where neither spokes nor tracks in their place have room, such as one beside the pad under the chip
//! with a track or via at its other end.

use std::collections::BTreeSet;

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Footprint, PadJoin, PadKind};
use ecad_route::Starved;

use super::{mending::Mended, starved};
use crate::Watch;

/// Joins them solid, each where the design rule check agrees and nothing else comes apart, and takes them off what is
/// left. `None` when it was stopped.
pub(super) fn join(mended: &mut Mended, watch: Watch) -> Option<Vec<(u32, u32)>> {
    let place = |pad: &Starved| (pad.footprint, pad.pad);
    let missing = Connectivity::new(mended.world.board()).missing();
    let mut joined = Vec::new();
    for pin in mended.left.iter().map(place).collect::<BTreeSet<_>>() {
        let board = mended.world.board();
        let part = board.footprints.get(pin.0 as usize);
        if !part.is_some_and(|part| is_pin_of_chip(part, pin.1 as usize)) {
            continue;
        }
        let Ok(done) = Command::JoinPads(vec![pin], Some(PadJoin::Solid)).on(board) else {
            continue;
        };
        let world = mended.world.filled(&done.board, watch.stop)?;
        // A rule can ask for spokes all the same, and without its spoke a pin may lose the pad under its chip.
        let still = starved(&world);
        let is_good = still.iter().all(|pad| place(pad) != pin && mended.left.contains(pad))
            && Connectivity::new(world.board()).missing() <= missing;
        if is_good {
            mended.left = still;
            mended.world = world;
            joined.push(pin);
        }
    }
    Some(joined)
}

/// Whether solder flows on a pad in an oven, and the part has more than two of them. A part with two ends stands up when
/// one of them melts later than the other, and a pad with a hole is soldered from the plane's cold side.
fn is_pin_of_chip(part: &Footprint, pad: usize) -> bool {
    let numbers: BTreeSet<&str> = part.pads.iter().map(|pad| pad.number.as_ref()).collect();
    numbers.len() > 2 && part.pads.get(pad).is_some_and(|pad| pad.kind == PadKind::Smd)
}

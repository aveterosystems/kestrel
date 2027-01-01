//! Pins of chips are joined solid where an area has too few spokes for them. A chip can't stand up in the oven, and short
//! tracks in the place of spokes look like something left over.

use std::{collections::BTreeSet, sync::Arc};

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Footprint, PadJoin, PadKind};
use ecad_route::{Starved, World};
use ecad_rules::count_ends;

use super::starved;
use crate::Watch;

pub(super) struct Joined {
    pub world: Arc<World>,
    /// Parts and pads, by their places in the board.
    pub pins: Vec<(u32, u32)>,
    /// The pads that still lack spokes.
    pub left: Vec<Starved>,
}

/// Joins them solid, each where the design rule check agrees and nothing else comes apart. `None` when it was stopped.
pub(super) fn join(world: &Arc<World>, left: Vec<Starved>, watch: Watch) -> Option<Joined> {
    let place = |pad: &Starved| (pad.footprint, pad.pad);
    let missing = Connectivity::new(world.board()).missing();
    let pads: BTreeSet<_> = left.iter().map(place).collect();
    let mut joined = Joined {
        world: world.clone(),
        pins: Vec::new(),
        left,
    };
    for pin in pads {
        let board = joined.world.board();
        let part = board.footprints.get(pin.0 as usize);
        if !part.is_some_and(|part| is_pin_of_chip(part, pin.1 as usize)) {
            continue;
        }
        let Ok(done) = Command::JoinPads(vec![pin], Some(PadJoin::Solid)).on(board) else {
            continue;
        };
        let world = joined.world.filled(&done.board, watch.stop)?;
        // A rule can ask for spokes all the same, and without its spoke a pin may lose the pad under its chip.
        let still = starved(&world);
        let is_good = still.iter().all(|pad| place(pad) != pin && joined.left.contains(pad))
            && Connectivity::new(world.board()).missing() <= missing;
        if is_good {
            joined.left = still;
            joined.world = world;
            joined.pins.push(pin);
        }
    }
    Some(joined)
}

/// Whether solder flows on a pad in an oven, and the part has more than two of them. A part with two ends stands up when
/// one of them melts later than the other, and a pad with a hole is soldered from the plane's cold side.
fn is_pin_of_chip(part: &Footprint, pad: usize) -> bool {
    count_ends(part) > 2 && part.pads.get(pad).is_some_and(|pad| pad.kind == PadKind::Smd)
}

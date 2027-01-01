//! Pins of chips are joined solid where an area has too few spokes for them. A chip can't stand up in the oven, and short
//! tracks in the place of spokes look like something left over.

use std::{collections::BTreeSet, sync::Arc};

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Footprint, PadJoin, PadKind};
use ecad_route::{Starved, World};
use ecad_rules::count_ends;

use super::{mending::has, starved};
use crate::Watch;

pub(super) struct Joined {
    pub world: Arc<World>,
    /// Parts and pads, by their places in the board.
    pub pins: Vec<(u32, u32)>,
    /// The pads that still lack spokes.
    pub left: Vec<Starved>,
}

/// Joins them solid, each where the design rule check agrees and nothing else comes apart. `None` when it was stopped.
pub(super) fn join(world: &Arc<World>, left: &[Starved], watch: Watch) -> Option<Joined> {
    let board = world.board();
    let pads: BTreeSet<_> = left.iter().map(|pad| (pad.footprint, pad.pad)).collect();
    let is_pin = |&(part, pad): &(u32, u32)| {
        let part = board.footprints.get(part as usize);
        part.is_some_and(|part| is_pin_of_chip(part, pad as usize))
    };
    let pins: Vec<_> = pads.into_iter().filter(is_pin).collect();
    let mut joined = Joined {
        world: world.clone(),
        pins: Vec::new(),
        left: left.to_vec(),
    };
    if pins.is_empty() {
        return Some(joined);
    }
    let before = Before {
        starved: starved(world),
        missing: Connectivity::new(board).missing(),
    };
    joined.add(&pins, &before, watch)?;
    let still = starved(&joined.world);
    joined.left.retain(|pad| has(&still, pad));
    Some(joined)
}

/// What the board lacked at first.
struct Before {
    starved: Vec<Starved>,
    missing: usize,
}

impl Joined {
    /// Joins all of them at once, or each half by itself when one of them won't do, as each try fills the areas again.
    fn add(&mut self, pins: &[(u32, u32)], before: &Before, watch: Watch) -> Option<()> {
        if let Ok(done) = Command::JoinPads(pins.to_vec(), Some(PadJoin::Solid)).on(self.world.board()) {
            let world = self.world.filled(&done.board, watch.stop)?;
            // A rule can ask for spokes all the same, and without its spoke a pin may lose the pad under its chip.
            let still = starved(&world);
            let lacks = |pad: &Starved| pins.contains(&(pad.footprint, pad.pad)) || !has(&before.starved, pad);
            if !still.iter().any(lacks) && Connectivity::new(world.board()).missing() <= before.missing {
                self.world = world;
                self.pins.extend(pins);
                return Some(());
            }
        }
        if pins.len() > 1 {
            let (first, second) = pins.split_at(pins.len() / 2);
            self.add(first, before, watch)?;
            self.add(second, before, watch)?;
        }
        Some(())
    }
}

/// Whether solder flows on a pad in an oven, and the part has more than two of them. A part with two ends stands up when
/// one of them melts later than the other, and a pad with a hole is soldered from the plane's cold side.
fn is_pin_of_chip(part: &Footprint, pad: usize) -> bool {
    count_ends(part) > 2 && part.pads.get(pad).is_some_and(|pad| pad.kind == PadKind::Smd)
}

//! Pads that do without spokes where an area has too few for them, as a short track in the place of a spoke looks like
//! something left over.
//!
//! Pins of chips are joined solid, as a chip can't stand up in the oven. A part with two ends can, when one of them melts
//! later than the other. Where such an end has a via of its own, the area leaves it alone and the via joins them.

use std::{collections::BTreeSet, sync::Arc};

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Board, Footprint, PadJoin, PadKind, Track};
use ecad_route::{Starved, World, to_own_via};
use ecad_rules::count_ends;

use super::{mending::has, starved};
use crate::Watch;

/// How an area joins a pad from now on.
#[derive(Clone)]
pub(crate) struct Join {
    /// Its part and its place in it.
    pub pad: (u32, u32),
    pub how: PadJoin,
    /// What leads to its via, where nothing did.
    track: Option<Track>,
}

pub(super) struct Joined {
    pub world: Arc<World>,
    pub joins: Vec<Join>,
    /// The pads that still lack spokes.
    pub left: Vec<Starved>,
}

/// Joins them so, each where the design rule check agrees and nothing else comes apart. `None` when it was stopped.
pub(super) fn join(world: &Arc<World>, left: &[Starved], watch: Watch) -> Option<Joined> {
    let mut seen = BTreeSet::new();
    let once = left.iter().filter(|pad| seen.insert((pad.footprint, pad.pad)));
    let joins: Vec<_> = once.filter_map(|pad| way_to_join(world, pad)).collect();
    let mut joined = Joined {
        world: world.clone(),
        joins: Vec::new(),
        left: left.to_vec(),
    };
    if joins.is_empty() {
        return Some(joined);
    }
    let before = Before {
        starved: starved(world),
        missing: Connectivity::new(world.board()).missing(),
    };
    joined.add(&joins, &before, watch)?;
    let still = starved(&joined.world);
    joined.left.retain(|pad| has(&still, pad));
    Some(joined)
}

/// The steps that set how the areas join these pads.
pub(super) fn commands(joins: &[Join]) -> Vec<Command> {
    let step = |how| Command::JoinPads(pads(joins, how), Some(how));
    let used = |how: &PadJoin| joins.iter().any(|join| join.how == *how);
    [PadJoin::Solid, PadJoin::None]
        .into_iter()
        .filter(used)
        .map(step)
        .collect()
}

pub(super) fn pads(joins: &[Join], how: PadJoin) -> Vec<(u32, u32)> {
    let so = joins.iter().filter(|join| join.how == how);
    so.map(|join| join.pad).collect()
}

/// A pad with a hole is soldered from the plane's cold side and keeps its spokes.
fn way_to_join(world: &Arc<World>, starved: &Starved) -> Option<Join> {
    let part = world.board().footprints.get(starved.footprint as usize)?;
    if part.pads.get(starved.pad as usize)?.kind != PadKind::Smd {
        return None;
    }
    let (how, track) = match is_chip(part) {
        true => (PadJoin::Solid, None),
        false => (PadJoin::None, to_own_via(world, starved)?),
    };
    let pad = (starved.footprint, starved.pad);
    Some(Join { pad, how, track })
}

fn is_chip(part: &Footprint) -> bool {
    count_ends(part) > 2
}

/// What the board lacked at first.
struct Before {
    starved: Vec<Starved>,
    missing: usize,
}

impl Joined {
    /// Joins all of them at once, or each half by itself when one of them won't do, as each try fills the areas again.
    fn add(&mut self, joins: &[Join], before: &Before, watch: Watch) -> Option<()> {
        if let Some(board) = with(self.world.board(), joins) {
            let world = self.world.filled(&board, watch.stop)?;
            // A rule can ask for spokes all the same, and without its spoke a pin may lose the pad under its chip.
            let still = starved(&world);
            let is_joined = |pad: &Starved| joins.iter().any(|join| join.pad == (pad.footprint, pad.pad));
            let lacks = |pad: &Starved| is_joined(pad) || !has(&before.starved, pad);
            if !still.iter().any(lacks) && Connectivity::new(world.board()).missing() <= before.missing {
                self.world = world;
                self.joins.extend_from_slice(joins);
                return Some(());
            }
        }
        if joins.len() > 1 {
            let (first, second) = joins.split_at(joins.len() / 2);
            self.add(first, before, watch)?;
            self.add(second, before, watch)?;
        }
        Some(())
    }
}

fn with(board: &Board, joins: &[Join]) -> Option<Board> {
    let mut board = board.clone();
    for command in commands(joins) {
        board = command.on(&board).ok()?.board;
    }
    Arc::make_mut(&mut board.tracks).extend(joins.iter().filter_map(|join| join.track));
    Some(board)
}

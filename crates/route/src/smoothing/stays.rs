//! The tracks that smoothing leaves as they are, wherever they lie.

use std::collections::HashSet;

use ecad_edit::{Groups, Item as Part};
use ecad_model::{NetId, Track};
use ecad_rules::{Constraint, Item};

use crate::world::World;

/// For each track of the board whether it stays: what is locked, both halves of pairs, and nets that were given their
/// length or have to have one.
pub(super) fn stays(world: &World) -> Vec<bool> {
    let (board, rules) = (world.board(), world.rules());
    let groups = Groups::on(board);
    let is_bend = |n: u32, track: &Track| {
        let around = groups.around(Part::Track(n));
        let mut around = around.iter().filter_map(|&group| groups.get(group));
        track.src.is_some_and(|src| rules.settings().tuned.contains(&src))
            || around.any(|group| group.generated.is_some())
    };
    let bends = (0..).zip(board.tracks.iter()).filter(|(n, track)| is_bend(*n, track));
    let mut kept: HashSet<NetId> = bends.map(|(_, track)| track.net).collect();
    let mates = kept.iter().filter_map(|&net| Some(rules.pair(net)?.other));
    kept.extend(mates.collect::<Vec<_>>());
    let nets: HashSet<NetId> = board.tracks.iter().map(|track| track.net).collect();
    kept.extend(nets.into_iter().filter(|&net| rules.is_side_by_side(net)));
    kept.insert(NetId::NONE);
    let has_length = |track: &Track| {
        let ask = |constraint| rules.ask(constraint, Item::Track(track), None, Some(track.layer));
        let (length, skew) = (ask(Constraint::Length), ask(Constraint::Skew));
        [length.min, length.opt, skew.opt, skew.max]
            .iter()
            .any(|asked| asked.is_some_and(|asked| asked > 0))
    };
    let stays =
        |(n, track): (u32, &Track)| kept.contains(&track.net) || groups.is_locked(Part::Track(n)) || has_length(track);
    (0..).zip(board.tracks.iter()).map(stays).collect()
}

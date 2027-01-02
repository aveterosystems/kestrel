//! Room for the spokes of a pad where tracks of other nets stand in their way. What is in the way is taken out from one
//! branch or pad to the next, and laid again beside a track that keeps the place of the spoke.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::{Board, NetId, Nm, Track, TrackShape};
use ecad_rules::ItemId;

use super::site::Site;
use super::{Starved, ways};
use crate::many::{ManyOptions, Watch, route_nets};
use crate::route::Laid;
use crate::world::World;

/// The board with room for the spokes of a pad.
#[derive(Clone, Debug, PartialEq)]
pub struct Cleared {
    /// The tracks and vias that go, by their numbers on the board.
    pub gone: BTreeSet<ItemId>,
    /// What comes in their place.
    pub laid: Laid,
    /// The tracks that do the work of the spokes, for where the area has none there by itself.
    pub spokes: Vec<Track>,
}

impl Cleared {
    /// The board with it, and with its spokes or without.
    pub fn on(&self, board: &Board, with_spokes: bool) -> Board {
        let mut board = without(board, &self.gone);
        let spokes = self.spokes.iter().filter(|_| with_spokes);
        Arc::make_mut(&mut board.tracks).extend(self.laid.tracks.iter().chain(spokes).cloned());
        Arc::make_mut(&mut board.vias).extend(self.laid.vias.iter().cloned());
        board
    }

    /// Takes out what is left hanging of what may go, and wasn't before.
    fn drop_loose(&mut self, board: &Board, joined: &Connectivity, may_go: &impl Fn(ItemId) -> bool) {
        let nets = nets_of(board, &self.gone);
        loop {
            let now = Connectivity::new(&self.on(board, true));
            let kept = |count: usize, item: fn(u32) -> ItemId| {
                (0..count as u32)
                    .map(item)
                    .filter(|item| !self.gone.contains(item))
                    .collect::<Vec<_>>()
            };
            let tracks = kept(board.tracks.len(), ItemId::Track)
                .into_iter()
                .zip((0..).map(Joined::Track));
            let vias = kept(board.vias.len(), ItemId::Via)
                .into_iter()
                .zip((0..).map(Joined::Via));
            let is_loose = |&(item, at): &(ItemId, Joined)| {
                let was = match item {
                    ItemId::Track(n) => Joined::Track(n as usize),
                    ItemId::Via(n) => Joined::Via(n as usize),
                    _ => return false,
                };
                let is_near = now.net_of(at).is_some_and(|net| nets.contains(&net));
                is_near && now.loose_end(at).is_some() && joined.loose_end(was).is_none() && may_go(item)
            };
            let loose: Vec<ItemId> = tracks.chain(vias).filter(is_loose).map(|(item, _)| item).collect();
            if loose.is_empty() {
                return;
            }
            self.gone.extend(loose);
        }
    }
}

/// So many ways to make room are tried, those that move the least first.
const TRIES: usize = 8;
/// So many goes with other prices the moved tracks get.
const GOES: usize = 4;
/// And so much time. What has no way soon leaves the pad as it was, as on a full board all of them together take minutes.
const TIME: Duration = Duration::from_secs(2);

/// Makes room for the missing spokes of a pad with what `may_move`, and takes the first way that is `good`. Nothing
/// that was joined is left open. The areas of the world have to be filled.
pub fn clear_for(
    world: &Arc<World>,
    pad: &Starved,
    may_move: impl Fn(ItemId) -> bool,
    stop: Option<&AtomicBool>,
    mut good: impl FnMut(&Cleared) -> bool,
) -> Option<Cleared> {
    let site = Site::new(world, pad)?;
    let joined = Connectivity::new(world.board());
    let may_go = |item: ItemId| may_move(item) && is_plain(world, item);
    let mut sets: Vec<(Nm, BTreeSet<ItemId>)> = Vec::new();
    for hits in ways::in_the_way(&site) {
        let hits: Vec<ItemId> = hits.into_iter().map(|n| world.thing(n).id).collect();
        if !hits.iter().all(|&item| may_go(item)) {
            continue;
        }
        let mut gone = BTreeSet::new();
        hits.into_iter()
            .for_each(|item| take_out(world, &joined, item, &may_go, &mut gone));
        if sets.iter().all(|(_, other)| *other != gone) {
            sets.push((size(world.board(), &gone), gone));
        }
    }
    sets.sort();
    let mut tries = sets.into_iter().take(TRIES);
    tries.find_map(|(_, gone)| {
        let mut cleared = lay_again(&site, pad, &joined, gone, stop)?;
        cleared.drop_loose(world.board(), &joined, &may_go);
        Some(cleared).filter(&mut good)
    })
}

/// Tracks that are straight, and of nets that aren't laid in pairs.
fn is_plain(world: &World, item: ItemId) -> bool {
    let board = world.board();
    let net = match item {
        ItemId::Track(n) => board
            .tracks
            .get(n as usize)
            .filter(|track| matches!(track.shape, TrackShape::Line { .. }))
            .map(|track| track.net),
        ItemId::Via(n) => board.vias.get(n as usize).map(|via| via.net),
        _ => None,
    };
    net.is_some_and(|net| net != NetId(0) && world.rules().pair(net).is_none())
}

/// Adds a track or via and what goes on from it, up to where something branches off or stays.
fn take_out(
    world: &World,
    joined: &Connectivity,
    item: ItemId,
    may_go: &impl Fn(ItemId) -> bool,
    gone: &mut BTreeSet<ItemId>,
) {
    let mut next = vec![item];
    while let Some(item) = next.pop() {
        if !gone.insert(item) {
            continue;
        }
        let ends = match item {
            ItemId::Track(n) => ends_of(world.board(), joined, n as usize),
            ItemId::Via(n) => {
                let others = joined.joined_to(Joined::Via(n as usize));
                if others.len() == 2 { vec![others] } else { Vec::new() }
            }
            _ => Vec::new(),
        };
        for end in ends {
            let laid = end.into_iter().filter_map(|other| match other {
                Joined::Track(n) => Some(ItemId::Track(n as u32)),
                Joined::Via(n) => Some(ItemId::Via(n as u32)),
                _ => None,
            });
            next.extend(laid.filter(|&other| may_go(other)));
        }
    }
}

/// What is at each end of a track. An end where more than one other thing is, is a branch and has none.
fn ends_of(board: &Board, joined: &Connectivity, n: usize) -> Vec<Vec<Joined>> {
    let track = &board.tracks[n];
    let TrackShape::Line { start, end } = track.shape else {
        return Vec::new();
    };
    let others = joined.joined_to(Joined::Track(n));
    let at = |place| {
        let here = others
            .iter()
            .filter(|&&other| joined.reaches(other, place, 0.0, track.layer));
        here.copied().collect::<Vec<Joined>>()
    };
    [start, end]
        .map(at)
        .into_iter()
        .filter(|here| here.len() == 1)
        .collect()
}

/// How much is moved. A via counts as much as some millimetres of track.
fn size(board: &Board, items: &BTreeSet<ItemId>) -> Nm {
    const VIA: Nm = 8_000_000;
    let one = |item: &ItemId| match item {
        ItemId::Track(n) => match board.tracks[*n as usize].shape {
            TrackShape::Line { start, end } => start.distance(end) as Nm,
            TrackShape::Arc(_) => 0,
        },
        _ => VIA,
    };
    items.iter().map(one).sum()
}

fn lay_again(
    before: &Site,
    pad: &Starved,
    joined: &Connectivity,
    gone: BTreeSet<ItemId>,
    stop: Option<&AtomicBool>,
) -> Option<Cleared> {
    let world = before.world;
    let without = world.filled(&without(world.board(), &gone), stop)?;
    let site = Site::new(&without, pad)?;
    let mut spokes = Vec::new();
    for _ in 0..pad.missing {
        spokes.push(ways::best(&site, &spokes, Some(before))?);
    }
    let mut board = without.board().clone();
    Arc::make_mut(&mut board.tracks).extend(spokes.iter().cloned());
    let kept = Arc::new(World::new(Arc::new(without.rules().after(&board))));
    let nets = nets_of(world.board(), &gone);
    let options = ManyOptions {
        nets: nets.iter().copied().collect(),
        tries: GOES,
        time: Some(TIME),
        ..ManyOptions::default()
    };
    let many = route_nets(
        &kept,
        &options,
        Watch {
            stop,
            ..Watch::default()
        },
    )?;
    let open: usize = nets.iter().map(|&net| joined.missing_on(net)).sum();
    let is_worse = many.open.len() > open || many.necks.iter().any(|neck| neck.is_too_long());
    (!is_worse).then_some(Cleared {
        gone,
        laid: many.laid,
        spokes,
    })
}

fn nets_of(board: &Board, items: &BTreeSet<ItemId>) -> BTreeSet<NetId> {
    let net = |item: &ItemId| match item {
        ItemId::Track(n) => board.tracks[*n as usize].net,
        ItemId::Via(n) => board.vias[*n as usize].net,
        _ => NetId(0),
    };
    items.iter().map(net).collect()
}

fn without(board: &Board, gone: &BTreeSet<ItemId>) -> Board {
    let tracks = (0..).zip(board.tracks.iter());
    let tracks = tracks.filter(|(n, _)| !gone.contains(&ItemId::Track(*n)));
    let vias = (0..).zip(board.vias.iter());
    let vias = vias.filter(|(n, _)| !gone.contains(&ItemId::Via(*n)));
    Board {
        tracks: Arc::new(tracks.map(|(_, track)| *track).collect()),
        vias: Arc::new(vias.map(|(_, via)| via.clone()).collect()),
        ..board.clone()
    }
}

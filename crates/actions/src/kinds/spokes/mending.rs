//! Gives pads the spokes they lack where they can't do without, first beside everything as it is, and then with tracks
//! moved out of the way. Each
//! change is kept only when the design rule check agrees on the board with its areas filled again.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_edit::{Command, Item};
use ecad_model::{Board, NetId, PadJoin, Track, Via};
use ecad_route::{Cleared, Starved, World, add_spokes, clear_for};
use ecad_rules::ItemId;

use super::{solid, starved};
use crate::Watch;

/// The board with the pads mended.
pub(crate) struct Mended {
    pub world: Arc<World>,
    /// Which tracks and vias of the board before are still there. They come first, and what is new after them.
    tracks: Vec<usize>,
    vias: Vec<usize>,
    /// The nets with tracks that made room.
    pub moved: Vec<NetId>,
    /// Pins that are joined without spokes now.
    pub solid: Vec<(u32, u32)>,
    /// The pads that still lack some, and how many got theirs.
    pub left: Vec<Starved>,
    pub mended: usize,
}

/// Mends as many pads as it can. The areas of the world have to be filled. `None` when it was stopped.
pub(super) fn mend(
    world: &Arc<World>,
    pads: &[Starved],
    may_move: impl Fn(Item) -> bool,
    watch: Watch,
) -> Option<Mended> {
    let board = world.board();
    let joined = solid::join(world, pads, watch)?;
    let lacking = joined.left.len();
    let mut mended = Mended {
        world: joined.world,
        tracks: (0..board.tracks.len()).collect(),
        vias: (0..board.vias.len()).collect(),
        moved: Vec::new(),
        solid: joined.pins,
        left: joined.left,
        mended: 0,
    };
    if lacking == 0 {
        return Some(mended);
    }
    mended.beside(watch)?;
    for pad in mended.left.clone() {
        // Moving tracks for one pad may have mended another.
        if mended.left.contains(&pad) {
            mended.make_room(&pad, &may_move, watch)?;
        }
    }
    mended.mended = lacking - mended.left.len();
    Some(mended)
}

impl Mended {
    /// What the board before had and this one hasn't.
    pub fn gone(&self, before: &Board) -> Vec<Item> {
        let gone = |kept: &[usize], count: usize| {
            let kept: BTreeSet<usize> = kept.iter().copied().collect();
            (0..count).filter(move |n| !kept.contains(n)).map(|n| n as u32)
        };
        let tracks = gone(&self.tracks, before.tracks.len()).map(Item::Track);
        tracks
            .chain(gone(&self.vias, before.vias.len()).map(Item::Via))
            .collect()
    }

    /// The step that joins its pins solid.
    pub fn joins(&self) -> Option<Command> {
        (!self.solid.is_empty()).then(|| Command::JoinPads(self.solid.clone(), Some(PadJoin::Solid)))
    }

    /// What it has besides that.
    pub fn came(&self) -> (Vec<Track>, Vec<Via>) {
        let board = self.world.board();
        let tracks = board.tracks.iter().skip(self.tracks.len());
        let vias = board.vias.iter().skip(self.vias.len());
        (tracks.cloned().collect(), vias.cloned().collect())
    }

    /// What it has besides a board of which nothing was moved.
    pub fn since(&self, before: &Board) -> (Vec<Track>, Vec<Via>) {
        let board = self.world.board();
        let tracks = board.tracks.iter().skip(before.tracks.len());
        let vias = board.vias.iter().skip(before.vias.len());
        (tracks.cloned().collect(), vias.cloned().collect())
    }

    /// Adds the spokes that have room as it is.
    fn beside(&mut self, watch: Watch) -> Option<()> {
        let spokes = add_spokes(&self.world, &self.left);
        if spokes.joined.is_empty() {
            return Some(());
        }
        let with = |joined: &[(Starved, Vec<Track>)]| {
            let mut board = self.world.board().clone();
            let tracks = joined.iter().flat_map(|(_, tracks)| tracks).cloned();
            Arc::make_mut(&mut board.tracks).extend(tracks);
            self.world.filled(&board, watch.stop)
        };
        let mut world = with(&spokes.joined)?;
        let still = starved(&world);
        // A pad keeps none that didn't mend it.
        let is_mended = |(pad, _): &(Starved, Vec<Track>)| !has(&still, pad);
        let (joined, failed): (Vec<_>, Vec<_>) = spokes.joined.into_iter().partition(is_mended);
        if !failed.is_empty() {
            world = with(&joined)?;
        }
        self.left.retain(|pad| !joined.iter().any(|(other, _)| other == pad));
        self.world = world;
        Some(())
    }

    /// Moves tracks out of the way of a pad's spokes, if that leaves nothing else worse.
    fn make_room(&mut self, pad: &Starved, may_move: &impl Fn(Item) -> bool, watch: Watch) -> Option<()> {
        let before = starved(&self.world);
        let missing = Connectivity::new(self.world.board()).missing();
        let mut better = None;
        let may_go = |item: ItemId| match item {
            ItemId::Track(n) => self
                .tracks
                .get(n as usize)
                .is_none_or(|&n| may_move(Item::Track(n as u32))),
            ItemId::Via(n) => self.vias.get(n as usize).is_none_or(|&n| may_move(Item::Via(n as u32))),
            _ => false,
        };
        let is_good = |cleared: &Cleared| {
            // The area may have its own spokes there by now, and then no others are needed.
            [false, true].into_iter().any(|with_spokes| {
                let board = cleared.on(self.world.board(), with_spokes);
                let Some(next) = self.world.filled(&board, watch.stop) else {
                    return false;
                };
                let still = starved(&next);
                let is_good = !has(&still, pad)
                    && still.iter().all(|other| has(&before, other))
                    && Connectivity::new(next.board()).missing() <= missing;
                if is_good {
                    better = Some((next, still));
                }
                is_good
            })
        };
        let cleared = clear_for(&self.world, pad, may_go, watch.stop, is_good);
        if watch
            .stop
            .is_some_and(|stop| stop.load(std::sync::atomic::Ordering::Relaxed))
        {
            return None;
        }
        let Some((cleared, (next, still))) = cleared.zip(better) else {
            return Some(());
        };
        let board = self.world.board();
        let nets = cleared.gone.iter().filter_map(|item| match item {
            ItemId::Track(n) => Some(board.tracks.get(*n as usize)?.net),
            ItemId::Via(n) => Some(board.vias.get(*n as usize)?.net),
            _ => None,
        });
        self.moved.extend(nets);
        self.moved.sort_unstable();
        self.moved.dedup();
        drop_gone(&mut self.tracks, |n| cleared.gone.contains(&ItemId::Track(n)));
        drop_gone(&mut self.vias, |n| cleared.gone.contains(&ItemId::Via(n)));
        self.left.retain(|pad| has(&still, pad));
        self.world = next;
        Some(())
    }
}

/// Whether a pad is among those that lack spokes, however many.
pub(super) fn has(starved: &[Starved], pad: &Starved) -> bool {
    let place = |pad: &Starved| (pad.footprint, pad.pad, pad.zone, pad.layer);
    starved.iter().any(|other| place(other) == place(pad))
}

fn drop_gone(kept: &mut Vec<usize>, is_gone: impl Fn(u32) -> bool) {
    let mut at = 0;
    kept.retain(|_| {
        at += 1;
        !is_gone(at - 1)
    });
}

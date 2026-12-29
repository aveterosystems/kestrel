//! The tracks as they are by now, and one round: a better way for every stretch, and all of them laid that go together.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ecad_connect::Connectivity;
use ecad_model::{Board, LayerId, NetId, Point, Rect, Track};
use ecad_rules::Constraint;

use super::sheet::{Change, Sheet};
use super::stays;
use crate::route::ends;
use crate::tool::Pen;
use crate::world::World;

/// What is known of a track besides the track itself.
#[derive(Clone, Copy)]
pub(super) struct About {
    /// Its number on the board that it all began with.
    pub from: Option<u32>,
    pub is_chosen: bool,
    pub stays: bool,
}

/// The way of a stretch, which says which one it is.
pub(super) type Way = (Pen, Vec<Point>);

/// Which change of which sheet.
pub(super) type At = (usize, usize);

pub(super) struct Work {
    pub world: Arc<World>,
    pub about: Vec<About>,
    pub nets: BTreeSet<NetId>,
    original: Arc<Vec<Track>>,
    /// How many connections are missing and how many ends are loose on each net at first.
    joined: BTreeMap<NetId, [usize; 2]>,
    /// Stretches that there is nothing better for as long as nothing changes near them.
    settled: HashSet<Way>,
    /// Those whose better way took something apart.
    refused: HashSet<Way>,
}

impl Work {
    pub fn new(world: &Arc<World>, tracks: &[u32], keep: &HashSet<u32>) -> Self {
        let board = world.board();
        let chosen: HashSet<u32> = tracks.iter().copied().collect();
        let stays = stays::stays(world);
        let about = (0..board.tracks.len() as u32).map(|n| About {
            from: Some(n),
            is_chosen: chosen.contains(&n),
            stays: keep.contains(&n) || stays[n as usize],
        });
        let nets = tracks.iter().filter_map(|&n| Some(board.tracks.get(n as usize)?.net));
        let nets: BTreeSet<NetId> = nets.filter(|&net| net != NetId::NONE).collect();
        Self {
            world: world.clone(),
            original: board.tracks.clone(),
            about: about.collect(),
            joined: joined(board, &nets),
            nets,
            settled: HashSet::new(),
            refused: HashSet::new(),
        }
    }

    pub fn board(&self) -> &Board {
        self.world.board()
    }

    pub fn is_done(&self, way: &Way) -> bool {
        self.settled.contains(way) || self.refused.contains(way)
    }

    /// The tracks that go from the board that it all began with, and those that come.
    pub fn changes(&self) -> (Vec<u32>, Vec<Track>) {
        let kept: HashSet<u32> = self.about.iter().filter_map(|about| about.from).collect();
        let mut gone: Vec<u32> = (0..self.original.len() as u32).filter(|n| !kept.contains(n)).collect();
        let now = self.board().tracks.iter().zip(&self.about);
        let mut new: Vec<Track> = now.filter(|(_, about)| about.from.is_none()).map(|(t, _)| *t).collect();
        // What went and came back is as it was.
        let look = |track: &Track| {
            let (a, b) = ends(track);
            (track.net, track.layer, track.width, a.min(b), a.max(b))
        };
        let old: HashMap<_, u32> = gone.iter().map(|&n| (look(&self.original[n as usize]), n)).collect();
        let mut back = HashSet::new();
        new.retain(|track| old.get(&look(track)).is_none_or(|&n| !back.insert(n)));
        gone.retain(|n| !back.contains(n));
        (gone, new)
    }

    /// Fills the areas round the tracks as they are now, after which every stretch is looked at again. `None` when it
    /// was stopped.
    pub fn refill(&mut self, stop: Option<&AtomicBool>) -> Option<()> {
        self.world = self.world.filled(self.board(), stop)?;
        self.settled.clear();
        Some(())
    }

    /// Lays each stretch that has a better way. Whether any had.
    pub fn round(&mut self, is_stopped: &(dyn Fn() -> bool + Sync)) -> bool {
        let mut sheets = self.look(is_stopped);
        for sheet in &mut sheets {
            self.settled.extend(sheet.settled.drain(..));
        }
        let mut laid = apart_from_each_other(&sheets);
        if laid.is_empty() || is_stopped() {
            return false;
        }
        let (mut world, mut about, clashing) = self.with(&sheets, &laid);
        if !clashing.is_empty() {
            laid.retain(|at| !clashing.contains(at));
            (world, about, _) = self.with(&sheets, &laid);
        }
        let of = |&(n, m): &At| &sheets[n].changes[m];
        let apart = self.taken_apart(world.board(), laid.iter().map(|at| of(at).way.0.net).collect());
        if !apart.is_empty() {
            let is_apart = |at: &At| apart.contains(&of(at).way.0.net);
            let refused = laid.iter().filter(|at| is_apart(at)).map(|at| of(at).way.clone());
            self.refused.extend(refused);
            laid.retain(|at| !is_apart(at));
            (world, about, _) = self.with(&sheets, &laid);
        }
        self.unsettle(laid.iter().map(of));
        (self.world, self.about) = (world, about);
        true
    }

    /// The nets that miss more connections or have more loose ends than at first.
    fn taken_apart(&self, board: &Board, nets: BTreeSet<NetId>) -> BTreeSet<NetId> {
        let now = joined(board, &nets).into_iter();
        let is_worse = |(net, now): &(NetId, [usize; 2])| {
            let was = self.joined.get(net);
            was.is_some_and(|was| now[0] > was[0] || now[1] > was[1])
        };
        now.filter(is_worse).map(|(net, _)| net).collect()
    }

    /// Has the stretches near what changed looked at again.
    fn unsettle<'a>(&mut self, changes: impl Iterator<Item = &'a Change>) {
        let place = |change: &Change| {
            let both = change.points.iter().chain(&change.way.1).copied();
            (change.way.0.layer, Rect::around(both).grown(change.way.0.width / 2))
        };
        let places: Vec<(LayerId, Rect)> = changes.map(place).collect();
        let most = self.world.rules().largest(Constraint::Clearance);
        self.settled.retain(|(pen, points)| {
            let reach = Rect::around(points.iter().copied()).grown(3 * most + pen.width);
            let is_near = |(layer, place): &(LayerId, Rect)| *layer == pen.layer && place.intersects(&reach);
            !places.iter().any(is_near)
        });
    }
}

/// The changes that don't take the same track as one before them, nor go on from it.
fn apart_from_each_other(sheets: &[Sheet]) -> Vec<At> {
    let mut laid = Vec::new();
    for (n, sheet) in sheets.iter().enumerate() {
        let mut used = HashSet::new();
        let mut ends: HashSet<Point> = HashSet::new();
        for (m, change) in sheet.changes.iter().enumerate() {
            let is_free = change.all_pieces().all(|piece| !used.contains(&piece));
            if is_free && change.goes_on_at.iter().all(|end| !ends.contains(end)) {
                used.extend(change.all_pieces());
                ends.extend(&change.goes_on_at);
                laid.push((n, m));
            }
        }
    }
    laid
}

/// The connections that are missing on some nets, and their loose ends.
fn joined(board: &Board, nets: &BTreeSet<NetId>) -> BTreeMap<NetId, [usize; 2]> {
    let copper = Connectivity::new(board);
    let mut joined: BTreeMap<NetId, [usize; 2]> = nets.iter().map(|&net| (net, [copper.missing_on(net), 0])).collect();
    for end in copper.loose_ends() {
        let net = copper.net_of(end.item);
        if let Some(counts) = net.and_then(|net| joined.get_mut(&net)) {
            counts[1] += 1;
        }
    }
    joined
}

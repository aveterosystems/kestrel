//! One known fault at a time, put into a board at a random place.
//!
//! - `gaps`: copper laid just too near other copper, the edge or a hole, and just far enough
//! - `sizes`: tracks, rings, holes and vias just too small, and just large enough
//! - `places`: copper on another net, across a track, in an area that forbids it, or taken away

pub mod gaps;
pub mod places;
pub mod sizes;

use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind};
use ecad_model::*;
use ecad_rules::ItemId;

use crate::dice::Dice;

/// A board with one fault, and what has to be said of it.
pub struct Fault {
    pub board: Board,
    /// Any one of these.
    pub kinds: Vec<Kind>,
    /// Those the finding has to name.
    pub items: Vec<ItemId>,
    /// Whether it is wrong at all, or just within what is allowed.
    pub is_wrong: bool,
    pub words: String,
}

impl Fault {
    pub fn is_told_in(&self, findings: &[Finding]) -> bool {
        let is_it = |f: &&Finding| self.kinds.contains(&f.kind) && self.items.iter().all(|id| f.items.contains(id));
        findings.iter().any(|f| is_it(&f))
    }
}

/// Puts one fault in a board, if a place for it was found.
pub type PutIn = fn(&Checked, &Board, &mut Dice) -> Option<Fault>;

pub const ALL: &[(&str, PutIn)] = &[
    ("copper too near copper", gaps::near_copper),
    ("a track too near the edge", gaps::near_edge),
    ("holes too near", gaps::near_holes),
    ("a track too narrow", sizes::narrow_track),
    ("a via too small", sizes::small_via),
    ("a ring too thin", sizes::thin_ring),
    ("a hole too small", sizes::small_hole),
    ("a track on another net", places::other_net),
    ("a track across another", places::crossing),
    ("a track where none may be", places::forbidden),
];

/// The copper that the picks below choose from.
fn some_track(board: &Board, dice: &mut Dice) -> Option<(usize, Track)> {
    let n = dice.below(board.tracks.len());
    board.tracks.get(n).map(|track| (n, *track))
}

/// A net that is not `net` and has some copper.
fn another_net(board: &Board, net: NetId, dice: &mut Dice) -> Option<NetId> {
    let other = |_| some_track(board, dice).map(|(_, track)| track.net);
    (0..10)
        .filter_map(other)
        .find(|&other| other != net && other != NetId::NONE)
}

fn with_track(board: &Board, track: Track) -> (Board, ItemId) {
    let mut board = board.clone();
    let tracks = Arc::make_mut(&mut board.tracks);
    tracks.push(track);
    let id = ItemId::Track(tracks.len() as u32 - 1);
    (board, id)
}

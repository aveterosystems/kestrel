//! Tidying tracks, as KiCad's "Cleanup tracks and vias" does: what is spare goes, tracks that go on in a line become
//! one, and tracks that lead nowhere go. What it would do is worked out first, to be shown, and done as one step.
//!
//! - `redundant`: tracks of no length, tracks and vias twice in one place, vias in through pads of their net. Tracks
//!   twice in one place go whatever is chosen, as in KiCad.
//! - `collinear`: two tracks in a line that nothing else meets between them, as one
//! - `dangling`: tracks with an end that nothing meets, until there are none
//!
//! Ported from `TRACKS_CLEANER` in KiCad's `pcbnew/tracks_cleaner.cpp`.
//! Copyright (C) 2004-2018 Jean-Pierre Charras. Copyright (C) 2011 Wayne Stambaugh.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

mod collinear;
mod dangling;
mod redundant;

use std::sync::Arc;

use ecad_edit::{Command, Item, Laying, New};
use ecad_model::{Board, LayerId, Point, Track, TrackShape};

/// What to tidy, as KiCad's three choices for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tidying {
    /// Vias twice in one place, and vias in through pads of their net.
    pub vias: bool,
    /// Tracks of no length, and tracks in a line joined.
    pub tracks: bool,
    /// Tracks with an end that nothing meets.
    pub dangling: bool,
}

impl Default for Tidying {
    fn default() -> Self {
        Self {
            vias: true,
            tracks: true,
            dangling: true,
        }
    }
}

/// One thing tidying does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tidied {
    pub kind: TidyKind,
    pub at: Point,
    pub layer: Option<LayerId>,
}

/// What kind of thing it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TidyKind {
    /// A track of no length goes.
    NoLength,
    /// A track that lies on another of the same width goes.
    TwiceTrack,
    /// A via in the same place as another goes.
    TwiceVia,
    /// A via in a through pad of its net goes.
    ViaInPad,
    /// Two tracks in a line become one.
    Joined,
    /// A track with an end that nothing meets goes.
    Dangling,
}

/// What tidying would do, and the step that does it. `None` when there is nothing to tidy.
#[derive(Clone, Debug)]
pub struct Tidy {
    pub done: Vec<Tidied>,
    pub command: Option<Command>,
}

/// Works out what tidying the whole board would do. Locked tracks and vias stay as they are.
pub fn tidy_tracks(board: &Board, what: Tidying) -> Tidy {
    let mut work = Work::new(board);
    if what.vias {
        redundant::vias(&mut work);
    }
    if what.tracks {
        redundant::no_length(&mut work);
    }
    redundant::twice_tracks(&mut work);
    if what.tracks {
        collinear::join(&mut work);
    }
    if what.dangling && dangling::remove(&mut work) && what.tracks {
        collinear::join(&mut work);
    }
    let command = work.command(board);
    Tidy {
        done: work.done,
        command,
    }
}

/// The tracks and vias as tidying leaves them so far, each with where it came from.
pub(crate) struct Work {
    /// Each with its place in the board's list, or `None` when it was made by joining.
    pub tracks: Vec<(Track, Option<u32>)>,
    /// Vias that go, by their place in the board's list.
    pub gone_vias: Vec<u32>,
    pub done: Vec<Tidied>,
    pub board: Board,
}

impl Work {
    fn new(board: &Board) -> Self {
        Self {
            tracks: board.tracks.iter().copied().zip((0..).map(Some)).collect(),
            gone_vias: Vec::new(),
            done: Vec::new(),
            board: board.clone(),
        }
    }

    pub fn note(&mut self, kind: TidyKind, at: Point, layer: Option<LayerId>) {
        self.done.push(Tidied { kind, at, layer });
    }

    /// The board with the tracks and vias as they are now, in the order of `tracks`.
    pub fn now(&self) -> Board {
        let mut board = self.board.clone();
        board.tracks = Arc::new(self.tracks.iter().map(|(t, _)| *t).collect());
        let vias = board.vias.iter().enumerate();
        let kept = vias.filter(|(n, _)| !self.gone_vias.contains(&(*n as u32)));
        board.vias = Arc::new(kept.map(|(_, v)| v.clone()).collect());
        board
    }

    fn command(&self, board: &Board) -> Option<Command> {
        let kept: std::collections::HashSet<u32> = self.tracks.iter().filter_map(|(_, from)| *from).collect();
        let mut remove: Vec<Item> = (0..board.tracks.len() as u32)
            .filter(|n| !kept.contains(n))
            .map(Item::Track)
            .collect();
        remove.extend(self.gone_vias.iter().map(|&n| Item::Via(n)));
        let add: Vec<New> = self
            .tracks
            .iter()
            .filter(|(_, from)| from.is_none())
            .map(|(t, _)| New::Track(*t))
            .collect();
        (!remove.is_empty() || !add.is_empty()).then_some(Command::Route {
            what: Laying::Tidy,
            remove,
            add,
        })
    }
}

/// The two ends of a track.
pub(crate) fn ends(track: &Track) -> (Point, Point) {
    match track.shape {
        TrackShape::Line { start, end } => (start, end),
        TrackShape::Arc(arc) => (arc.start, arc.end),
    }
}

//! Pushing tracks and vias of other nets aside, so that what is laid or dragged has room, with every rule kept.
//!
//! What is laid or dragged **moves**. Lines of other nets that it comes too close to go round it, and push what
//! they come too close to in turn. A line may only push those of a lower rank, and goes round the others. Vias are
//! moved straight away and take the ends of their lines with them. Pads, locked or curved tracks, the edge and rule
//! areas never move, and when nothing can go round them, the push fails as a whole.
//!
//! - `piece`: one piece of copper, and how far two of them keep apart
//! - `line`: tracks of one net that run on from one to the next
//! - `walk`: taking a line round a ring
//! - `hits`: the first thing a piece is too close to
//! - `shove`: the push, one thing at a time
//! - `via`: moving a via, and the ends of its lines with it
//! - `smooth`: taking out the corners that pushed lines no longer need
//!
//! Ported from KiCad's `pcbnew/router/pns_shove.cpp` and `pns_optimizer.cpp`, much shortened.
//! Copyright (C) 2013-2014 CERN, Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod hits;
mod line;
mod piece;
mod shove;
mod smooth;
mod via;
mod walk;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_edit::Item;
use ecad_model::{NetId, Via};
use ecad_rules::ItemId;

use crate::room::Room;
use crate::route::Laid;
use crate::shape::Corners;
use crate::tool::Tool;
use crate::world::World;
use line::Line;
pub(crate) use piece::{Piece, drill_of};

/// What has been pushed aside, as it is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pushed {
    lines: Vec<Line>,
    vias: Vec<MovedVia>,
    /// What is on the board and is not there any more: what was pushed, and what the caller takes away itself.
    gone: HashSet<ItemId>,
}

/// A via of the board somewhere else.
#[derive(Clone, Debug, PartialEq)]
struct MovedVia {
    n: u32,
    via: Via,
    rank: u32,
}

impl Pushed {
    /// Nothing pushed yet, without some things of the board, which are taken away by what moves.
    pub fn without(items: impl IntoIterator<Item = ItemId>) -> Self {
        Self {
            gone: items.into_iter().collect(),
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.vias.is_empty()
    }

    /// The tracks and vias where they are now.
    pub fn laid(&self) -> Laid {
        Laid {
            tracks: self.lines.iter().flat_map(Line::laid).collect(),
            vias: self.vias.iter().map(|moved| moved.via.clone()).collect(),
        }
    }

    /// The tracks and vias of the board that were pushed.
    pub fn replaced(&self) -> Vec<Item> {
        let tracks = self
            .lines
            .iter()
            .flat_map(|line| line.tracks.iter().map(|&n| Item::Track(n)));
        tracks.chain(self.vias.iter().map(|moved| Item::Via(moved.n))).collect()
    }

    fn add_line(&mut self, line: Line) -> usize {
        self.gone.extend(line.tracks.iter().map(|&n| ItemId::Track(n)));
        self.lines.push(line);
        self.lines.len() - 1
    }

    fn add_via(&mut self, n: u32, via: Via) -> usize {
        self.gone.insert(ItemId::Via(n));
        self.vias.push(MovedVia { n, via, rank: 0 });
        self.vias.len() - 1
    }
}

/// Pushes for one route or drag. It remembers what the rules asked, as the next move asks the same again.
pub(crate) struct Pusher {
    world: Arc<World>,
    /// Of what moves. Its own copper is never pushed.
    net: NetId,
    rooms: Vec<Room>,
    apart: HashMap<(piece::Kind, piece::Kind), f64>,
    looked_at: u64,
}

impl Pusher {
    pub fn new(world: Arc<World>, net: NetId) -> Self {
        Self {
            world,
            net,
            rooms: Vec::new(),
            apart: HashMap::new(),
            looked_at: 0,
        }
    }

    /// Goes up with the time that is spent, like [`Room::work`].
    pub fn work(&self) -> u64 {
        self.looked_at + self.rooms.iter().map(Room::work).sum::<u64>()
    }

    fn room(&mut self, tool: Tool) -> &mut Room {
        let at = self.rooms.iter().position(|room| *room.tool() == tool);
        let at = at.unwrap_or_else(|| {
            self.rooms.push(Room::new(self.world.clone(), tool, Corners::FortyFive));
            self.rooms.len() - 1
        });
        &mut self.rooms[at]
    }

    /// How far apart the middles of two pieces have to stay.
    fn apart(&mut self, a: &Piece, b: &Piece) -> f64 {
        let watched = |piece: &Piece| {
            let (x, y) = piece.ends();
            self.world.watched().has(x, y, piece.tool().half())
        };
        // In places that the project's own rules look into, the answer depends on the place.
        if watched(a) || watched(b) {
            return piece::apart(&self.world, a, b);
        }
        let key = (a.kind(), b.kind());
        if let Some(&known) = self.apart.get(&key) {
            return known;
        }
        let need = piece::apart(&self.world, a, b);
        self.apart.insert(key, need);
        need
    }
}

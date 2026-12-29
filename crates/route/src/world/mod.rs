//! The board as the router sees it: everything that a track may have to keep away from, found by place.
//!
//! - `thing`: one thing to keep away from, and its exact outlines
//! - `drilled`: pads and vias, which can look different on each layer
//! - `index`: finds what is near a leg
//! - `watched`: places that the project's own rules look into, where they can ask for something else
//! - `pour`: the filled copper of areas, which is in nobody's way but can be started from and ended on

mod drilled;
mod index;
mod pour;
mod thing;
mod watched;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ecad_model::{Board, LayerSet, NetId, Nm, Point, Rect, Track};
use ecad_rules::{BoardEdge, Item, Rules};

use crate::shape::on_leg;
use index::Index;
pub(crate) use index::Leg;
use pour::Pours;
pub(crate) use thing::{Kind, Thing};
use watched::Watched;

/// Made once for a state of the board, and shared by all routes on it.
pub struct World {
    rules: Arc<Rules>,
    things: Vec<Thing>,
    index: Index,
    watched: Watched,
    /// Shared by worlds with the same areas, as outlines that were asked for are kept in it.
    pours: Arc<Pours>,
    copper: LayerSet,
    /// `None` when nothing tells what is board and what is not.
    edge: Option<BoardEdge>,
}

impl World {
    /// Finds a place for everything on the board of these rules.
    pub fn new(rules: Arc<Rules>) -> Self {
        let board = rules.board();
        let things = thing::all(&rules);
        let copper = board.copper().collect();
        Self {
            index: Index::new(&things, copper),
            things,
            watched: Watched::new(&rules),
            pours: Arc::new(Pours::new(board)),
            copper,
            edge: Some(BoardEdge::new(board)).filter(BoardEdge::is_whole),
            rules,
        }
    }

    /// The same with a board on which other tracks lie, and the areas are as they were.
    pub(crate) fn with_tracks(&self, tracks: Vec<Track>) -> Self {
        let board = Board {
            tracks: Arc::new(tracks),
            ..self.board().clone()
        };
        Self {
            pours: self.pours.clone(),
            ..Self::new(Arc::new(self.rules.after(&board)))
        }
    }

    /// The same with another board, whose areas are filled round what is on it. `None` when it was stopped.
    pub fn filled(&self, board: &Board, stop: Option<&AtomicBool>) -> Option<Arc<Self>> {
        let control = ecad_fill::Control { stop, progress: None };
        let filled = ecad_fill::fill(self.rules.after(board), &control)?;
        let mut board = board.clone();
        filled.put_into(&mut board, &filled.areas());
        Some(Arc::new(Self::new(Arc::new(filled.rules().after(&board)))))
    }

    /// The rules it was made with.
    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// The board as it was then.
    pub fn board(&self) -> &Board {
        self.rules.board()
    }

    pub(crate) fn copper(&self) -> LayerSet {
        self.copper
    }

    pub(crate) fn thing(&self, n: u32) -> &Thing {
        &self.things[n as usize]
    }

    pub(crate) fn len(&self) -> usize {
        self.things.len()
    }

    /// The item a thing is, or is a part of.
    pub(crate) fn item(&self, n: u32) -> Option<Item<'_>> {
        self.thing(n).id.find(self.board())
    }

    /// Everything on some of `layers` with a box within `reach` of the leg from `a` to `b`.
    pub(crate) fn near(&self, a: Point, b: Point, reach: Nm, layers: LayerSet) -> impl Iterator<Item = u32> + '_ {
        let all = self.index.near(a, b, reach, layers);
        all.filter(move |&n| self.thing(n).layers.0 & layers.0 != 0)
    }

    /// Whether a place is not on the board, as far as its edge tells.
    pub(crate) fn is_outside(&self, at: Point) -> bool {
        self.edge.as_ref().and_then(|edge| edge.contains(at)) == Some(false)
    }

    /// The nearest place on the edge.
    pub(crate) fn nearest_edge(&self, at: Point) -> Option<Point> {
        let sides = self.edge.iter().flat_map(BoardEdge::sides);
        let places = sides.map(|&(a, b)| on_leg(at, a, b));
        places.min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
    }

    pub(crate) fn watched(&self) -> &Watched {
        &self.watched
    }

    /// The filled area of a net that a place is in.
    pub(crate) fn pour_at(&self, at: Point, layers: LayerSet, net: Option<NetId>) -> Option<pour::Hit> {
        self.pours.at(self.board(), at, layers, net)
    }

    /// Every filled piece of any net that a place is in.
    pub(crate) fn pours_at(&self, at: Point) -> impl Iterator<Item = pour::Hit> + '_ {
        self.pours.all_at(self.board(), at)
    }
}

/// A box round a leg.
pub(crate) fn box_of(a: Point, b: Point) -> Rect {
    Rect::around([a, b])
}

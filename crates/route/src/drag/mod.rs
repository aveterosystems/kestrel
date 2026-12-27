//! Dragging a corner, a leg, an arc or a via of tracks that are on the board.
//!
//! - `tracks`: a corner, a leg or a via, with the tracks that lead to it
//! - `held`: what is dragged, and why it cannot be
//! - `arm`: the track from there to the next place that stays
//! - `joint`: new ways for the arms of a corner or via
//! - `slide`: a leg that keeps its direction while its neighbours grow and shrink
//! - `pushing`: pushing aside what is in the way of it
//! - `mate`: the leg of the other half of a pair, which goes along
//! - `bow`: an arc in a corner, which gets another radius

mod arm;
mod bow;
mod held;
mod joint;
mod mate;
mod pushing;
mod slide;
mod tracks;

use std::sync::Arc;

use ecad_edit::{Command, Item};
use ecad_model::{LayerId, NetId, Nm, Point};

use crate::clash::Clash;
use crate::route::{Laid, Mode};
use crate::world::World;
pub(crate) use arm::Arm;
use bow::BowDrag;
pub use held::NoDrag;
pub(crate) use held::drills;
pub(crate) use joint::{cost, plain_ways};
use tracks::TrackDrag;

/// How to drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragOptions {
    /// Tracks on this layer are taken before others.
    pub layer: LayerId,
    /// A leg does not walk around things: it stops at them.
    pub mode: Mode,
    /// How far from a thing the pointer may be and still mean it.
    pub reach: Nm,
}

/// The board as it would be if the user let go now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dragged {
    pub laid: Laid,
    /// What is on the board and has to be hidden, as it goes.
    pub replaced: Vec<Item>,
    /// Whether it is where the pointer is, or as near to it as it has room.
    pub arrives: bool,
    /// What it is too close to, the worst first. Only [`Mode::Mark`] lets that happen.
    pub clashes: Vec<Clash>,
}

/// Something that is being dragged.
pub struct Drag(Held);

enum Held {
    Track(Box<TrackDrag>),
    Bow(Box<BowDrag>),
}

impl Drag {
    /// Takes the corner, leg, arc or via at a place. A leg of one half of a pair takes the leg of the other beside it.
    pub fn start(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        match TrackDrag::start(world.clone(), at, options) {
            Err(NoDrag::Arc) => BowDrag::start(world, at, options).map(|drag| Self(Held::Bow(Box::new(drag)))),
            other => other.map(|drag| Self(Held::Track(Box::new(drag)))),
        }
    }

    /// Breaks the track at a place, and takes the corner that this makes.
    pub fn broken(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        TrackDrag::broken(world, at, options).map(|drag| Self(Held::Track(Box::new(drag))))
    }

    /// Whether it is an arc, which gets another radius.
    pub fn is_arc(&self) -> bool {
        matches!(self.0, Held::Bow(_))
    }

    /// Follows the pointer. The board stays as it is.
    pub fn move_to(&mut self, pointer: Point) -> Dragged {
        match &mut self.0 {
            Held::Track(drag) => drag.move_to(pointer),
            Held::Bow(drag) => drag.move_to(pointer),
        }
    }

    /// What keeps it from a place, or what it runs into where that is let through.
    pub fn in_the_way(&mut self, pointer: Point) -> Vec<Clash> {
        match &mut self.0 {
            Held::Track(drag) => drag.in_the_way(pointer),
            // shortcut: what stops an arc isn't marked, as the room doesn't say it of arcs. Mark it once that does.
            Held::Bow(_) => Vec::new(),
        }
    }

    /// The net of what is dragged.
    pub fn net(&self) -> NetId {
        match &self.0 {
            Held::Track(drag) => drag.net(),
            Held::Bow(drag) => drag.net(),
        }
    }

    /// Lays it as it was last shown, as one step. `None` when nothing has changed.
    pub fn command(&self) -> Option<Command> {
        match &self.0 {
            Held::Track(drag) => drag.command(),
            Held::Bow(drag) => drag.command(),
        }
    }
}

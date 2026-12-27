//! Dragging a corner, a leg or a via of tracks that are on the board.
//!
//! - `held`: what is dragged, and why it cannot be
//! - `arm`: the track from there to the next place that stays
//! - `joint`: new ways for the arms of a corner or via
//! - `slide`: a leg that keeps its direction while its neighbours grow and shrink
//! - `pushing`: pushing aside what is in the way of it
//! - `mate`: the leg of the other half of a pair, which goes along

mod arm;
mod held;
mod joint;
mod mate;
mod pushing;
mod slide;

use std::sync::Arc;

use ecad_edit::{Command, Item, Laying, New};
use ecad_model::{LayerId, NetId, Nm, Point, Via};
use ecad_rules::ItemId;

use crate::clash::{Clash, ClashKind, worst_of_each};
use crate::push::{Pushed, Pusher};
use crate::room::Room;
use crate::route::{Laid, Mode};
use crate::shape::{Corners, Path};
use crate::tool::{Pen, Tool};
use crate::world::World;
pub(crate) use arm::Arm;
use held::Held;
pub use held::NoDrag;
pub(crate) use held::drills;
pub(crate) use joint::{cost, plain_ways};
use mate::Mate;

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
pub struct Drag {
    world: Arc<World>,
    mode: Mode,
    held: Held,
    /// One for each arm.
    rooms: Vec<Room>,
    /// One for each look of the via.
    via_rooms: Vec<Room>,
    /// The last place that it could be at, and the tracks for that.
    at: Point,
    paths: Vec<(Pen, Path)>,
    /// Made when something is first pushed aside.
    pusher: Option<Pusher>,
    /// What is pushed aside for the place it is at.
    pushed: Pushed,
    /// The leg of the other half of a pair, beside a held leg, which goes along.
    mate: Option<Mate>,
}

impl Drag {
    /// Takes the corner, leg or via at a place. A leg of one half of a pair takes the leg of the other beside it.
    pub fn start(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        let mut drag = Self::start_alone(world, at, options)?;
        if drag.held.is_leg {
            drag.take_mate(&options);
        }
        Ok(drag)
    }

    fn start_alone(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        let held = Held::pick(&world, at, &options)?;
        let room = |tool| Room::new(world.clone(), tool, Corners::FortyFive);
        let rooms = held.arms.iter().map(|arm| room(Tool::Track(arm.pen))).collect();
        let via = held.via.as_ref().map(|(n, _)| ItemId::Via(*n));
        let drills = held.drills(&world).into_iter();
        let via_rooms = drills.map(|drill| room(Tool::Via(drill)).without(via)).collect();
        Ok(Self {
            at: held.at,
            paths: Vec::new(),
            mode: options.mode,
            held,
            rooms,
            via_rooms,
            world,
            pusher: None,
            pushed: Pushed::default(),
            mate: None,
        })
    }

    /// Follows the pointer. The board stays as it is.
    pub fn move_to(&mut self, pointer: Point) -> Dragged {
        let before = self.spot();
        let mut arrives = if self.held.is_leg {
            self.slide_to(pointer)
        } else {
            self.joint_to(pointer)
        };
        if self.mode == Mode::Push && !self.push_aside() {
            self.go_back(before.clone());
            arrives = false;
        }
        let is_marked = self.mode == Mode::Mark;
        let mut clashes = if is_marked { self.clashes() } else { Vec::new() };
        if clashes.iter().any(|clash| clash.kind == ClashKind::Outside) {
            self.go_back(before);
            (arrives, clashes) = (false, self.clashes());
        }
        if !self.is_moved() {
            self.pushed = Pushed::default();
        }
        Dragged {
            laid: self.laid(),
            replaced: if self.is_moved() { self.replaced() } else { Vec::new() },
            arrives,
            clashes,
        }
    }

    /// What keeps it from a place, or what it runs into where that is let through.
    pub fn in_the_way(&mut self, pointer: Point) -> Vec<Clash> {
        if self.mode == Mode::Mark {
            return self.clashes();
        }
        if self.held.is_leg {
            let path = self.path_at(pointer);
            let legs = path.iter().flat_map(Path::legs);
            return worst_of_each(legs.flat_map(|(a, b)| self.rooms[0].clashes(a, b)).collect());
        }
        let rooms = if self.via_rooms.is_empty() {
            self.rooms.get_mut(..1).unwrap_or_default()
        } else {
            &mut self.via_rooms
        };
        worst_of_each(
            rooms
                .iter_mut()
                .flat_map(|room| room.clashes(pointer, pointer))
                .collect(),
        )
    }

    /// The net of what is dragged.
    pub fn net(&self) -> NetId {
        let via = self.held.via.as_ref().map(|(_, via)| via.net);
        via.or(self.held.arms.first().map(|arm| arm.pen.net))
            .unwrap_or_default()
    }

    /// Lays it as it was last shown, as one step. `None` when it is where it was.
    pub fn command(&self) -> Option<Command> {
        let laid = self.laid();
        let tracks = laid.tracks.into_iter().map(New::Track);
        self.is_moved().then(|| Command::Route {
            what: if self.held.via.is_some() {
                Laying::DragVia
            } else {
                Laying::DragTrack
            },
            remove: self.replaced(),
            add: tracks.chain(laid.vias.into_iter().map(New::Via)).collect(),
        })
    }

    fn is_moved(&self) -> bool {
        self.at != self.held.at
    }

    /// What is laid again, and what is pushed aside.
    fn laid(&self) -> Laid {
        let mut laid = self.own_laid();
        let pushed = self.pushed.laid();
        laid.tracks.extend(pushed.tracks);
        laid.vias.extend(pushed.vias);
        laid
    }

    fn replaced(&self) -> Vec<Item> {
        let mut replaced = self.own_replaced();
        replaced.extend(self.pushed.replaced());
        replaced
    }

    fn own_laid(&self) -> Laid {
        if !self.is_moved() {
            return Laid::default();
        }
        let new = self
            .paths
            .iter()
            .flat_map(|(pen, path)| path.legs().map(|(a, b)| pen.leg(a, b)));
        let kept = self.held.arms.iter().filter_map(|arm| arm.kept);
        let via = self.held.via.as_ref().map(|(_, via)| Via {
            at: self.at,
            src: None,
            ..via.clone()
        });
        let mut laid = Laid {
            tracks: new.chain(kept).collect(),
            vias: via.into_iter().collect(),
        };
        if let Some(mate) = &self.mate {
            laid.tracks.extend(mate.drag.own_laid().tracks);
        }
        laid
    }

    fn own_replaced(&self) -> Vec<Item> {
        let gone = self.held.arms.iter().flat_map(|arm| &arm.gone);
        let mut tracks: Vec<u32> = gone.chain(&self.held.stubs).copied().collect();
        tracks.sort_unstable();
        tracks.dedup();
        let via = self.held.via.as_ref().map(|(n, _)| Item::Via(*n));
        let mate = self.mate.iter().flat_map(|mate| mate.drag.own_replaced());
        tracks.into_iter().map(Item::Track).chain(via).chain(mate).collect()
    }

    fn clashes(&mut self) -> Vec<Clash> {
        let mut clashes = Vec::new();
        for (pen, path) in &self.paths {
            let room = self.rooms.iter_mut().find(|room| *room.tool() == Tool::Track(*pen));
            if let Some(room) = room {
                clashes.extend(path.legs().flat_map(|(a, b)| room.clashes(a, b)));
            }
        }
        for room in &mut self.via_rooms {
            clashes.extend(room.clashes(self.at, self.at));
        }
        if let Some(mate) = &mut self.mate {
            clashes.extend(mate.drag.clashes());
        }
        worst_of_each(clashes)
    }
}

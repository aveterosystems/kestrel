//! A corner, a leg or a via that is dragged, with the tracks that lead to it.

use std::sync::Arc;

use ecad_edit::{Command, Item, Laying, New};
use ecad_model::{NetId, Point, Via};
use ecad_rules::ItemId;

use super::held::Held;
use super::mate::Mate;
use super::{DragOptions, Dragged, NoDrag};
use crate::clash::{Clash, ClashKind, worst_of_each};
use crate::push::{Pushed, Pusher};
use crate::room::Room;
use crate::route::{Laid, Mode};
use crate::shape::{Corners, Path};
use crate::tool::{Pen, Tool};
use crate::world::World;

/// It is being dragged.
pub(super) struct TrackDrag {
    pub(super) world: Arc<World>,
    pub(super) mode: Mode,
    pub(super) held: Held,
    /// One for each arm.
    pub(super) rooms: Vec<Room>,
    /// One for each look of the via.
    pub(super) via_rooms: Vec<Room>,
    /// The last place that it could be at, and the tracks for that.
    pub(super) at: Point,
    pub(super) paths: Vec<(Pen, Path)>,
    /// Made when something is first pushed aside.
    pub(super) pusher: Option<Pusher>,
    /// What is pushed aside for the place it is at.
    pub(super) pushed: Pushed,
    /// The leg of the other half of a pair, beside a held leg, which goes along.
    pub(super) mate: Option<Mate>,
}

impl TrackDrag {
    /// Takes the corner, leg or via at a place. A leg of one half of a pair takes the leg of the other beside it.
    pub fn start(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        let mut drag = Self::start_alone(world, at, options)?;
        if drag.held.is_leg {
            drag.take_mate(&options);
        }
        Ok(drag)
    }

    /// Puts a corner into a track, which then follows the pointer.
    pub fn broken(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        let held = Held::broken(&world, at, &options)?;
        Ok(Self::of(world, held, options.mode))
    }

    pub(super) fn start_alone(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        let held = Held::pick(&world, at, &options)?;
        Ok(Self::of(world, held, options.mode))
    }

    fn of(world: Arc<World>, held: Held, mode: Mode) -> Self {
        let room = |tool| Room::new(world.clone(), tool, Corners::FortyFive);
        let rooms = held.arms.iter().map(|arm| room(Tool::Track(arm.pen))).collect();
        let via = held.via.as_ref().map(|(n, _)| ItemId::Via(*n));
        let drills = held.drills(&world).into_iter();
        let via_rooms = drills.map(|drill| room(Tool::Via(drill)).without(via)).collect();
        Self {
            at: held.at,
            paths: Vec::new(),
            mode,
            held,
            rooms,
            via_rooms,
            world,
            pusher: None,
            pushed: Pushed::default(),
            mate: None,
        }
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

    /// Lays it as it was last shown, as one step. `None` when it is where it was, unless a track was broken there.
    pub fn command(&self) -> Option<Command> {
        let laid = self.laid();
        // A corner taken along its own track is a break at another place.
        let is_straight = laid.tracks.len() == 1 && self.held.arms.iter().all(|arm| arm.gone.len() == 1);
        if !self.is_moved() || (self.held.broken.is_some() && is_straight) {
            return self
                .held
                .halves(&self.world, self.at)
                .map(|(track, halves)| Command::Route {
                    what: Laying::Break,
                    remove: vec![Item::Track(track)],
                    add: halves.map(New::Track).to_vec(),
                });
        }
        Some(Command::Route {
            what: match (&self.held.via, self.held.broken) {
                (Some(_), _) => Laying::DragVia,
                (None, Some(_)) => Laying::Break,
                _ => Laying::DragTrack,
            },
            remove: self.replaced(),
            add: laid
                .tracks
                .into_iter()
                .map(New::Track)
                .chain(laid.vias.into_iter().map(New::Via))
                .collect(),
        })
    }

    pub(super) fn is_moved(&self) -> bool {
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

    pub(super) fn own_laid(&self) -> Laid {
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

    pub(super) fn own_replaced(&self) -> Vec<Item> {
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

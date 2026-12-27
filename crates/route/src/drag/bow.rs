//! An arc in a corner that is dragged: its radius follows the pointer, and the tracks beside it grow and shrink.

use std::sync::Arc;

use ecad_edit::Command;
use ecad_model::{NetId, Point};
use ecad_rules::ItemId;

use super::held::spot_at;
use super::{DragOptions, Dragged, NoDrag};
use crate::room::Room;
use crate::rounding::{Bent, Corner, is_clear, own, room_for};
use crate::route::{Laid, Mode};
use crate::world::World;

/// Stopping ends as near to things as this.
const NEAR: f64 = 1_000.0;

pub(super) struct BowDrag {
    world: Arc<World>,
    room: Room,
    mode: Mode,
    corner: Corner,
    /// How much of each leg the arc took, and takes now.
    before: f64,
    now: f64,
    /// How much further from the corner it was taken than its middle is.
    aside: f64,
}

impl BowDrag {
    pub fn start(world: Arc<World>, at: Point, options: DragOptions) -> Result<Self, NoDrag> {
        let ItemId::Track(n) = spot_at(&world, at, &options)?.item else {
            return Err(NoDrag::Nothing);
        };
        let corner = own(&world, n).and_then(|own| Corner::of_arc(own, n));
        let corner = corner.ok_or(NoDrag::Arc)?;
        let before = corner.arc.ok_or(NoDrag::Arc)?.1;
        let mut drag = Self {
            room: room_for(&world, corner.pen, &[corner]),
            world,
            mode: options.mode,
            corner,
            before,
            now: before,
            aside: 0.0,
        };
        drag.aside = drag.depth(at) - drag.depth(corner.arc_of(before).mid);
        Ok(drag)
    }

    // shortcut: an arc stops at what is in the way, also where tracks are pushed aside or go round. Push once the
    // router pushes with arcs.
    pub fn move_to(&mut self, pointer: Point) -> Dragged {
        let wanted = self.corner.length_at((self.depth(pointer) - self.aside).max(0.0));
        let longest = Bent::default().legs(&self.corner);
        let wanted = wanted.min(longest[0]).min(longest[1]);
        let arrives = self.has_room(wanted);
        if arrives {
            self.now = wanted;
        } else {
            self.go_near(wanted);
        }
        let bent = self.bent();
        Dragged {
            laid: Laid {
                tracks: bent.iter().flat_map(|bent| bent.tracks(&self.world)).collect(),
                vias: Vec::new(),
            },
            replaced: bent.map(|bent| bent.replaced()).unwrap_or_default(),
            arrives,
            clashes: Vec::new(),
        }
    }

    pub fn net(&self) -> NetId {
        self.corner.pen.net
    }

    pub fn command(&self) -> Option<Command> {
        self.bent().map(|bent| bent.command(&self.world))
    }

    /// `None` when it is as it was.
    fn bent(&self) -> Option<Bent> {
        let mut bent = Bent::default();
        ((self.now - self.before).abs() >= 1.0).then(|| {
            bent.bend(&self.corner, self.now);
            bent
        })
    }

    fn has_room(&mut self, length: f64) -> bool {
        self.mode == Mode::Mark || is_clear(&mut self.room, &self.corner, length)
    }

    /// As near to it as there is room, from where it is.
    fn go_near(&mut self, mut blocked: f64) {
        while (blocked - self.now).abs() > NEAR {
            let middle = (blocked + self.now) / 2.0;
            if self.has_room(middle) {
                self.now = middle;
            } else {
                blocked = middle;
            }
        }
    }

    /// How far a place is from the corner, towards the middle of the arc.
    fn depth(&self, at: Point) -> f64 {
        let middle = self.corner.arc_of(self.before).mid - self.corner.at;
        let from = at - self.corner.at;
        let length = (middle.x as f64).hypot(middle.y as f64).max(1.0);
        (from.x as f64 * middle.x as f64 + from.y as f64 * middle.y as f64) / length
    }
}

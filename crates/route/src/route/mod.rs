//! A route while it is being laid.
//!
//! A [`Route`] starts on something, follows the pointer with a **head**, and keeps what a click fixes as
//! **stages**. Each stage is on one layer, and may end with a via that leads to the next.
//!
//! - `options`: what the user has chosen
//! - `start`: where a route can start, and why it cannot
//! - `spot`: what is under the pointer
//! - `sizes`: how wide tracks and how large vias have to be
//! - `trail`: which way the pointer went
//! - `head`: the part that follows the pointer
//! - `neck`: leaving and reaching a pad on a narrower track
//! - `pushing`: the head when what is in its way is pushed aside
//! - `stage`: fixing the head and taking it back
//! - `change`: other layers, widths and modes on the way
//! - `finish`: going on to the nearest thing by itself
//! - `replaced`: old tracks that the new ones make needless
//! - `result`: what is drawn, and the command that lays it

mod change;
mod finish;
mod head;
mod neck;
mod options;
mod pushing;
mod replaced;
mod result;
mod sizes;
mod spot;
mod stage;
mod start;
mod trail;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, ViaSpan};
use ecad_rules::ItemId;

use crate::push::Pusher;
use crate::room::Room;
use crate::search::PadEnd;
use crate::shape::{Heading, Path};
use crate::tool::Pen;
use crate::world::World;
pub use finish::Unfinished;
use head::Head;
use neck::Neck;
pub use options::{Mode, Options, Through};
pub(crate) use pushing::part_of;
pub(crate) use result::length_of;
pub use result::{Laid, Preview};
pub use sizes::{USUAL_VIA, USUAL_WIDTH, Widths};
pub(crate) use sizes::{clearance, drill, span_to, widths};
pub(crate) use spot::{Look, Spot, ends, find, look_for, only, straight_out};
pub use stage::Fixed;
use stage::Stage;
pub use start::Refusal;
use trail::Trail;

/// See the [module](self).
pub struct Route {
    world: Arc<World>,
    options: Options,
    origin: Origin,
    stages: Vec<Stage>,
    /// The track of the head.
    pen: Pen,
    room: Room,
    /// What it is at the pads it starts and ends on, where that is less.
    necks: [Option<Neck>; 2],
    /// The layer to go to with the next click.
    next: Option<Next>,
    via_room: Option<Room>,
    trail: Trail,
    head: Head,
    /// The way to the last place of the pointer that could be reached, which the next one goes by.
    arrived: Path,
    pointer: Point,
    is_done: bool,
    stop: Option<Arc<AtomicBool>>,
    /// Made when something is first pushed aside.
    pusher: Option<Pusher>,
}

/// Where a route starts.
#[derive(Clone, Copy, Debug)]
struct Origin {
    at: Point,
    /// `None` when it starts on nothing.
    item: Option<ItemId>,
    layers: LayerSet,
    end: Option<PadEnd>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Next {
    layer: LayerId,
    /// Of the via that leads there.
    span: ViaSpan,
}

impl Route {
    /// The net it is laid for.
    pub fn net(&self) -> NetId {
        self.pen.net
    }

    /// The layer the head is on.
    pub fn layer(&self) -> LayerId {
        self.pen.layer
    }

    /// The layer that the next click leads to through a via, if one was asked for.
    pub fn next_layer(&self) -> Option<LayerId> {
        self.next.map(|next| next.layer)
    }

    /// The distance that the head asks others to keep.
    pub fn clearance(&self) -> Nm {
        clearance(&self.world, self.pen, self.start_of_head())
    }

    /// The width of the head.
    pub fn width(&self) -> Nm {
        self.pen.width
    }

    /// The choices as they are now.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Whether it has arrived on something and is only waiting to be laid.
    pub fn is_done(&self) -> bool {
        self.is_done
    }

    /// Follows the pointer. The board stays as it is.
    pub fn move_to(&mut self, pointer: Point) -> Preview {
        self.pointer = pointer;
        if !self.is_done {
            self.trail.add(pointer, self.options.corners);
            self.head = self.head_to(pointer, head::WORK);
        }
        self.preview()
    }

    /// The other way round the first corner. It stays so until the next click.
    pub fn switch_posture(&mut self) -> Preview {
        self.trail.switch();
        self.again()
    }

    /// The head once more, for the same place of the pointer.
    fn again(&mut self) -> Preview {
        if !self.is_done {
            // The way there was belongs to other choices.
            self.arrived = Path::default();
            self.head = self.head_to(self.pointer, head::WORK);
        }
        self.preview()
    }

    fn start_of_head(&self) -> Point {
        let last = self.stages.last().and_then(|stage| stage.path.end());
        last.or(self.head.exit.end()).unwrap_or(self.origin.at)
    }

    /// The direction of the track that the head goes on from.
    fn heading(&self) -> Option<Heading> {
        let last = self
            .stages
            .last()
            .filter(|stage| stage.leads_to == self.pen.layer && stage.via.is_none());
        let last = last.map_or(&self.head.exit, |stage| &stage.path);
        last.last_heading()
    }
}

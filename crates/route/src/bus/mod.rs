//! Laying the tracks of several nets at once, side by side: a bus.
//!
//! A [`BusRoute`] follows the pointer with a **middle line**, found as if it were one track as wide as all of them
//! with the gaps between. The tracks go beside it in the order their pads stand in, the gap apart through every
//! corner. They come in to that from the pads they start on at 45 degrees, one after the other so that no two come
//! too close, and go out in the same way to the pads they end on or to a row of vias. Each is held to the rules on
//! its own, and to every other one.
//!
//! - `pick`: what a bus can start on: pads, vias and loose ends of tracks
//! - `start`: starting on them, and going on from a row of vias
//! - `row`: which way pads stand in a row, and in what order
//! - `lanes`: the tracks beside the middle line, and how they lead in and out
//! - `head`: the middle line to the pointer, as the mode for obstacles says
//! - `ends`: the pads and vias that the tracks end on
//! - `held`: holding the tracks to the rules
//! - `result`: what is drawn, and the command that lays it

mod ends;
mod head;
mod held;
mod lanes;
mod pick;
mod result;
mod row;
mod start;

use std::sync::Arc;

use ecad_model::{Grid, LayerId, NetId, Nm, Point, Via, ViaSpan};

use crate::push::{Pushed, Pusher};
use crate::room::Room;
use crate::route::{Options, Through};
use crate::shape::{Corners, Path};
use crate::world::World;
use crate::{Fixed, Mode, Preview};
pub use pick::{BusEnd, bus_end_at, bus_ends_in};
use row::Row;
pub use start::NoBus;

/// See the [module](self).
pub struct BusRoute {
    world: Arc<World>,
    options: Options,
    /// In the order they stand beside each other.
    nets: Vec<NetId>,
    /// What clicks have finished: each on one layer, ending in vias.
    runs: Vec<Run>,
    /// The one on the layer now.
    run: Run,
    head: Head,
    /// For the middle line, one track as wide as all of them.
    wide: Room,
    rooms: Vec<Room>,
    via_rooms: Vec<Room>,
    /// The layer to go to with the next click, and the span of the vias that lead there.
    next: Option<(LayerId, ViaSpan)>,
    pointer: Point,
    is_done: bool,
    pusher: Option<Pusher>,
}

/// All tracks on one layer, from where they start.
#[derive(Clone, Debug)]
struct Run {
    layer: LayerId,
    lanes: Lanes,
    from: Row,
    /// How far all go straight on past the pads before they come to their lanes.
    hold: f64,
    /// What clicks have fixed of the middle line. It starts in the middle of the row.
    middle: Path,
    /// The tracks, from the clicks before and the head.
    tracks: Vec<Vec<Point>>,
    /// Where it ends.
    to: Option<End>,
    /// What this and the runs before push aside.
    pushed: Pushed,
}

/// How the tracks lie beside each other on a layer.
#[derive(Clone, Debug, PartialEq)]
struct Lanes {
    widths: Vec<Nm>,
    /// Between two tracks, edge to edge. More where the rules ask for more between two nets.
    gap: Nm,
    /// How far the middle of each is from the middle line, from the first to the last.
    offsets: Vec<f64>,
    /// How near the middles of two tracks may come, by the rules.
    apart: Vec<Vec<f64>>,
}

/// What a run ends on.
#[derive(Clone, Debug)]
enum End {
    Vias(Vec<Via>),
    Pads(Row),
}

/// The part that follows the pointer.
#[derive(Clone, Debug, Default)]
struct Head {
    middle: Path,
    arrives: bool,
    to: Option<End>,
    tracks: Vec<Vec<Point>>,
    clashes: Vec<crate::Clash>,
    pushed: Option<Pushed>,
    /// As that of its run.
    hold: f64,
}

impl BusRoute {
    /// The nets, in the order their tracks lie beside each other.
    pub fn nets(&self) -> &[NetId] {
        &self.nets
    }

    /// Between two tracks, edge to edge.
    pub fn gap(&self) -> Nm {
        self.run.lanes.gap
    }

    /// How wide the tracks are, when all are as wide.
    pub fn width(&self) -> Option<Nm> {
        let widths = &self.run.lanes.widths;
        widths.iter().all(|width| *width == widths[0]).then_some(widths[0])
    }

    pub fn layer(&self) -> LayerId {
        self.run.layer
    }

    /// The layer that the next click leads to, through a via for each track.
    pub fn next_layer(&self) -> Option<LayerId> {
        self.next.map(|(layer, _)| layer)
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Whether it has arrived on pads and is only waiting to be laid.
    pub fn is_done(&self) -> bool {
        self.is_done
    }

    /// Whether the head ends on the pads at the other end.
    pub fn arrives_on_pads(&self) -> bool {
        matches!(self.head.to, Some(End::Pads(_))) || self.is_done
    }

    /// Whether there is room for the tracks at all, as far as they are shown.
    pub fn has_room(&self) -> bool {
        self.head.tracks.iter().any(|track| track.len() > 1)
    }

    /// Follows the pointer.
    pub fn move_to(&mut self, pointer: Point) -> Preview {
        self.pointer = pointer;
        if !self.is_done {
            self.head = self.head_to(pointer);
        }
        self.preview()
    }

    /// Fixes the head as it was last shown, as far as that came. Arrived when every track ends on a pad.
    pub fn fix(&mut self) -> Fixed {
        if self.is_done {
            return Fixed::Arrived;
        }
        let has_any = self.head.middle.points().len() > 1 || self.head.to.is_some();
        if !has_any || !self.has_room() {
            return Fixed::Nothing;
        }
        let head = std::mem::take(&mut self.head);
        for &at in head.middle.points().iter().skip(1) {
            self.run.middle.go_to(at);
        }
        self.run.tracks = head.tracks;
        self.run.pushed = head.pushed.unwrap_or_else(|| self.run.pushed.clone());
        match head.to {
            Some(End::Pads(pads)) => {
                self.run.to = Some(End::Pads(pads));
                self.is_done = true;
                Fixed::Arrived
            }
            Some(End::Vias(vias)) => {
                self.through(vias);
                Fixed::GoesOn
            }
            None => Fixed::GoesOn,
        }
    }

    /// Takes the last click back. `false` when there is none.
    pub fn take_back(&mut self) -> bool {
        self.is_done = false;
        if self.run.middle.points().len() > 1 {
            let mut points = self.run.middle.points().to_vec();
            points.pop();
            self.run.middle = Path::through(points);
        } else if let Some(before) = self.runs.pop() {
            self.run = Run { to: None, ..before };
            self.make_rooms();
        } else {
            return false;
        }
        self.run.to = None;
        // The way out of the pads and the corner after it do not stand by themselves.
        while !self.lay_fixed() && self.run.middle.points().len() > 1 {
            let mut points = self.run.middle.points().to_vec();
            points.pop();
            self.run.middle = Path::through(points);
        }
        self.next = None;
        self.head = self.head_to(self.pointer);
        true
    }

    /// Goes to another layer with the next click, through a row of vias where the head ends. It stays on this one
    /// when the rules keep one of the nets off the other, unless faults are only marked.
    pub fn change_layer(&mut self, layer: LayerId, through: Through) -> Preview {
        let may = self.options.mode == Mode::Mark || self.allowed_layers().contains(layer);
        let can = self.world.copper().contains(layer) && may && !self.is_done && layer != self.run.layer;
        let span = can.then(|| crate::route::span_to(&self.world, self.run.layer, layer, through));
        self.next = span.flatten().map(|span| (layer, span));
        self.move_to(self.pointer)
    }

    /// The other layers that vias of a span the board allows may take all tracks on to.
    pub fn reachable_layers(&self, through: Through) -> Vec<LayerId> {
        let others = self.allowed_layers();
        let others = others.iter().filter(|&layer| layer != self.run.layer);
        let can = |layer: LayerId| crate::route::span_to(&self.world, self.run.layer, layer, through).is_some();
        others.filter(|&layer| can(layer)).collect()
    }

    /// Another gap between the tracks, or the least that the rules allow. [`Self::gap`] says what it is.
    pub fn set_gap(&mut self, gap: Option<Nm>) -> Preview {
        self.options.gap = gap;
        self.change_lanes()
    }

    /// Another width for all tracks, or what the rules prefer for each.
    pub fn set_width(&mut self, width: Option<Nm>) -> Preview {
        self.options.width = width;
        self.change_lanes()
    }

    /// Another size and hole for the vias from here on, or those the rules prefer.
    pub fn set_via(&mut self, via: Option<(Nm, Nm)>) -> Preview {
        self.options.via = via;
        self.move_to(self.pointer)
    }

    /// What to do about things in the way, from here on.
    pub fn set_mode(&mut self, mode: Mode) -> Preview {
        self.options.mode = mode;
        self.change_lanes()
    }

    /// How the middle line turns, from here on.
    pub fn set_corners(&mut self, corners: Corners) -> Preview {
        self.options.corners = straight(corners);
        self.make_rooms();
        self.move_to(self.pointer)
    }

    /// How far from a thing the pointer may be and still mean it, and the grid for where there is nothing.
    pub fn set_aim(&mut self, reach: Nm, grid: Grid) {
        (self.options.reach, self.options.grid) = (reach, grid);
    }

    /// Lays the whole run out with the widths and gap that are chosen now, or leaves it when what clicks have fixed has
    /// no room for them.
    fn change_lanes(&mut self) -> Preview {
        let new = self.lanes_on(self.run.layer, &self.run.from.at);
        let old = std::mem::replace(&mut self.run.lanes, new);
        self.make_rooms();
        if !self.lay_fixed() {
            self.run.lanes = old;
            self.make_rooms();
        }
        self.move_to(self.pointer)
    }

    /// Lays the tracks along what clicks have fixed of the run again. `false` when they have no room there.
    fn lay_fixed(&mut self) -> bool {
        let Some(tracks) = self.tracks_along(&self.run.middle, None) else {
            return false;
        };
        let head = Head {
            tracks,
            ..Head::default()
        };
        let base = self.runs.last().map(|run| run.pushed.clone()).unwrap_or_default();
        let pushed = match self.options.mode {
            Mode::Push => self.push(&head, &base).filter(|_| self.is_apart(&head)),
            Mode::Mark => Some(base),
            _ => self.is_clear(&head).then_some(base),
        };
        let Some(pushed) = pushed else { return false };
        (self.run.tracks, self.run.pushed) = (head.tracks, pushed);
        true
    }
}

/// Arcs would need arcs beside them, so a bus keeps to straight legs.
fn straight(corners: Corners) -> Corners {
    match corners {
        Corners::Rounded => Corners::FortyFive,
        other => other,
    }
}

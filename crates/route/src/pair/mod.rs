//! Laying both tracks of a differential pair at once, at the pair's width and gap.
//!
//! A [`PairRoute`] follows the pointer with a **middle line**, found as if it were one track as wide as both with
//! their gap, which may pass over copper of either half. The two tracks go either side of it, the gap apart through
//! every corner, and lead in from the two pads or vias they start on and out to the two they end on. Each is then
//! held to the rules on its own, and the two to each other. On another layer both go through a via, side by side.
//!
//! - `start`: where a pair starts, and its sizes
//! - `halves`: the two tracks either side of the middle line
//! - `head`: the middle line to the pointer, as the mode for obstacles says
//! - `holds`: how far the halves stay apart off fine-pitch pads before they come together
//! - `vias`: two vias side by side
//! - `result`: what is drawn, and the command that lays it
//! - `whole`: a pair laid from part to part with nobody at the pointer
//! - `widened`: its halves as wide as they should be from where there is room
//!
//! Ported in idea from KiCad's `pcbnew/router/pns_diff_pair.cpp` and `pns_diff_pair_placer.cpp`, much shortened.
//! Copyright (C) 2013-2015 CERN, Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod halves;
mod head;
mod holds;
mod result;
mod start;
mod vias;
mod whole;
mod widened;

use std::sync::Arc;

use ecad_model::{Grid, LayerId, NetId, Nm, Point, Via, ViaSpan};

use crate::push::{Pushed, Pusher};
use crate::room::Room;
use crate::route::{Options, Through};
use crate::shape::Path;
use crate::world::World;
pub(crate) use halves::nearest as halves_nearest;
pub use start::NoPair;
pub(crate) use start::sizes;
pub use whole::{Stretch, WholePair, route_pair};

/// See the [module](self).
pub struct PairRoute {
    world: Arc<World>,
    options: Options,
    /// The half that was clicked first, and the other.
    nets: [NetId; 2],
    width: Nm,
    gap: Nm,
    /// What clicks have finished: each on one layer, ending in vias.
    runs: Vec<Run>,
    /// The one on the layer now.
    run: Run,
    head: Head,
    /// For the middle line, one track as wide as both halves and their gap.
    wide: Room,
    rooms: [Room; 2],
    via_rooms: Vec<Room>,
    /// The layer to go to with the next click, and the span of the vias that lead there.
    next: Option<(LayerId, ViaSpan)>,
    pointer: Point,
    is_done: bool,
    pusher: Option<Pusher>,
}

/// Both halves on one layer, from where they start.
#[derive(Clone, Debug)]
struct Run {
    layer: LayerId,
    /// How wide each track is, and the gap between them.
    sizes: (Nm, Nm),
    /// Where each half starts: the middle of a pad or via.
    from: [Point; 2],
    /// What clicks have fixed of the middle line. It starts between the two.
    middle: Path,
    /// How far both halves go straight out from where they start, apart as they are there, before they come in to
    /// the pitch.
    hold: f64,
    /// The two tracks, from the clicks before and the head.
    halves: [Vec<Point>; 2],
    /// Where it ends.
    to: Option<End>,
    /// What this and the runs before push aside.
    pushed: Pushed,
}

/// What a run ends on.
#[derive(Clone, Debug)]
enum End {
    Vias(Box<[Via; 2]>),
    Pads([Point; 2]),
}

/// The part that follows the pointer.
#[derive(Clone, Debug, Default)]
struct Head {
    middle: Path,
    arrives: bool,
    to: Option<End>,
    halves: [Vec<Point>; 2],
    clashes: Vec<crate::Clash>,
    pushed: Option<Pushed>,
    /// How far the halves go straight out from where they start and into where they end, apart as they are there.
    holds: [f64; 2],
}

impl PairRoute {
    /// The two nets, the one it started on first.
    pub fn nets(&self) -> [NetId; 2] {
        self.nets
    }

    /// How wide each track is, and the gap between them.
    pub fn sizes(&self) -> (Nm, Nm) {
        (self.width, self.gap)
    }

    pub fn layer(&self) -> LayerId {
        self.run.layer
    }

    /// The layer that the next click leads to, through two vias.
    pub fn next_layer(&self) -> Option<LayerId> {
        self.next.map(|(layer, _)| layer)
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Whether it has arrived on the two pads of the pair and is only waiting to be laid.
    pub fn is_done(&self) -> bool {
        self.is_done
    }

    /// Follows the pointer.
    pub fn move_to(&mut self, pointer: Point) -> crate::Preview {
        self.pointer = pointer;
        if !self.is_done {
            self.head = self.head_to(pointer);
        }
        self.preview()
    }

    /// Fixes the head. Arrived when it ends on the two pads of the pair.
    pub fn fix(&mut self) -> crate::Fixed {
        if self.is_done {
            return crate::Fixed::Arrived;
        }
        let head = std::mem::take(&mut self.head);
        let has_any = head.middle.points().len() > 1 || head.to.is_some();
        if !has_any || (!head.arrives && self.options.mode != crate::Mode::Mark) {
            self.head = head;
            return crate::Fixed::Nothing;
        }
        if self.run.middle.points().len() == 1 {
            self.run.hold = head.holds[0];
        }
        for &at in head.middle.points().iter().skip(1) {
            self.run.middle.go_to(at);
        }
        self.run.halves = head.halves;
        self.run.pushed = head.pushed.unwrap_or_else(|| self.run.pushed.clone());
        match head.to {
            Some(End::Pads(pads)) => {
                self.run.to = Some(End::Pads(pads));
                self.is_done = true;
                crate::Fixed::Arrived
            }
            Some(End::Vias(vias)) => {
                self.through(*vias);
                crate::Fixed::GoesOn
            }
            None => crate::Fixed::GoesOn,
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
            self.make_rooms(self.run.sizes);
        } else {
            return false;
        }
        self.run.to = None;
        self.next = None;
        self.head = self.head_to(self.pointer);
        true
    }

    /// Goes to another layer with the next click, through two vias where the head ends. It stays on this one when the
    /// rules keep either net off the other, unless faults are only marked.
    pub fn change_layer(&mut self, layer: LayerId, through: Through) -> crate::Preview {
        let is_copper = self.world.copper().contains(layer);
        let may =
            self.options.mode == crate::Mode::Mark || Self::allowed_layers(&self.world, self.nets).contains(layer);
        let can = is_copper && may && !self.is_done && layer != self.run.layer;
        self.next = can
            .then(|| crate::route::span_to(&self.world, self.run.layer, layer, through))
            .flatten()
            .map(|span| (layer, span));
        self.move_to(self.pointer)
    }

    /// The other layers a pair of vias of a span the board allows may take both tracks on to, but for those that
    /// either net is kept off.
    pub fn reachable_layers(&self, through: Through) -> Vec<LayerId> {
        let allowed = Self::allowed_layers(&self.world, self.nets);
        let others = allowed.iter().filter(|&layer| layer != self.run.layer);
        let can = |layer: LayerId| crate::route::span_to(&self.world, self.run.layer, layer, through).is_some();
        others.filter(|&layer| can(layer)).collect()
    }

    /// Another width and gap, or those the rules prefer: now if no click has fixed anything on this layer yet, and
    /// otherwise from the next layer on. [`Self::sizes`] says what they are, as the rules may ask for others.
    pub fn set_sizes(&mut self, width: Option<Nm>, gap: Option<Nm>) -> crate::Preview {
        (self.options.width, self.options.gap) = (width, gap);
        if self.run.middle.points().len() == 1 {
            self.make_rooms(self.sizes_to_come());
        }
        self.move_to(self.pointer)
    }

    /// Another size and hole for the vias from here on, or those the rules prefer.
    pub fn set_via(&mut self, via: Option<(Nm, Nm)>) -> crate::Preview {
        self.options.via = via;
        self.move_to(self.pointer)
    }

    /// What to do about things in the way, from here on.
    pub fn set_mode(&mut self, mode: crate::Mode) -> crate::Preview {
        self.options.mode = mode;
        self.move_to(self.pointer)
    }

    /// How the middle line turns, from here on.
    pub fn set_corners(&mut self, corners: crate::Corners) -> crate::Preview {
        // Arcs would need arcs either side; a pair keeps to straight legs.
        self.options.corners = match corners {
            crate::Corners::Rounded => crate::Corners::FortyFive,
            other => other,
        };
        self.make_rooms(self.run.sizes);
        self.move_to(self.pointer)
    }

    /// How far from a thing the pointer may be and still mean it, and the grid for where there is nothing.
    pub fn set_aim(&mut self, reach: Nm, grid: Grid) {
        (self.options.reach, self.options.grid) = (reach, grid);
    }
}

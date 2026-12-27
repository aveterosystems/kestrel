//! Other layers, widths and modes on the way.

use ecad_model::{Grid, LayerId, LayerSet, Nm, Point, ViaSpan};
use ecad_rules::Constraint;

use super::neck::Neck;
use super::options::{Mode, Through};
use super::spot::{Spot, only};
use super::{Next, Preview, Route, sizes};
use crate::room::Room;
use crate::shape::Corners;
use crate::tool::{Drill, Pen, Tool};

impl Route {
    /// Goes to another layer with the next click, through a via where the head ends. The layer that the head
    /// is on already calls it off. No via is needed where the start or the end of the head is on both layers.
    /// It stays where it is when the rules keep the net off that layer, unless faults are only marked.
    pub fn change_layer(&mut self, layer: LayerId, through: Through) -> Preview {
        let may = self.options.mode == Mode::Mark || self.world.rules().layers_for(self.pen.net).contains(layer);
        if !self.world.copper().contains(layer) || self.is_done || !may {
            return self.preview();
        }
        (self.next, self.via_room) = (None, None);
        if layer != self.pen.layer {
            let here = self.layers_of_start();
            if self.head.path.is_empty() && here.contains(layer) {
                self.go_on_layer(layer);
                self.start_trail();
            } else {
                self.next = self.span_to(layer, through).map(|span| Next { layer, span });
                self.fit_via_to(self.pointer);
            }
        }
        self.again()
    }

    /// The other layers it may go on to from the head: through a via of a span the board allows, or without one
    /// while the head is still on copper that is there as well. Those the net is kept off are left out.
    pub fn reachable_layers(&self, through: Through) -> Vec<LayerId> {
        let here = self.layers_of_start();
        let is_on_start = self.head.path.is_empty();
        let can = |layer: LayerId| (is_on_start && here.contains(layer)) || self.span_to(layer, through).is_some();
        let allowed = self.world.rules().layers_for(self.pen.net);
        let others = allowed.iter().filter(|&layer| layer != self.pen.layer);
        others.filter(|&layer| can(layer)).collect()
    }

    /// Where the copper at the start of the head is.
    pub(super) fn layers_of_start(&self) -> LayerSet {
        match self.stages.last() {
            None => self.origin.layers,
            Some(stage) => match (&stage.via, stage.on) {
                (Some(via), _) => via.pads,
                (None, Some(spot)) => spot.layers,
                (None, None) => only(stage.leads_to),
            },
        }
    }

    fn span_to(&self, layer: LayerId, through: Through) -> Option<ViaSpan> {
        sizes::span_to(&self.world, self.pen.layer, layer, through)
    }

    /// The via that leads to the next layer.
    pub(super) fn drill_to(&self, next: Option<Next>, at: Point) -> Option<Drill> {
        let span = next?.span;
        let kind = self.world.board().kind_of_span(span);
        let chosen = self.options.via;
        Some(sizes::drill(&self.world, self.pen.net, at, kind, span.layers, chosen))
    }

    /// Takes the via that the rules prefer at a place, as the project's own rules may ask for others elsewhere.
    pub(super) fn fit_via_to(&mut self, at: Point) {
        let drill = self.drill_to(self.next, at);
        if self.drill() != drill {
            let room = |drill| Room::new(self.world.clone(), Tool::Via(drill), self.options.corners);
            self.via_room = drill.map(room);
        }
    }

    /// The via that the next click would lay.
    pub(super) fn drill(&self) -> Option<Drill> {
        match self.via_room.as_ref()?.tool() {
            Tool::Via(drill) => Some(*drill),
            Tool::Track(_) => None,
        }
    }

    /// Whether what the head ends on leads to the next layer by itself.
    pub(super) fn goes_on_from(&self, spot: &Spot) -> bool {
        self.next.is_some_and(|next| spot.layers.contains(next.layer))
    }

    /// Whether a via there would be too close to one of the route itself.
    pub(super) fn is_near_own_via(&self, at: Point) -> bool {
        let Some(drill) = self.drill() else {
            return false;
        };
        let new = drill.via(at);
        let rules = self.world.rules();
        self.stages.iter().filter_map(|stage| stage.via.as_ref()).any(|via| {
            let (new, via) = (ecad_rules::Item::Via(&new), (via, ecad_rules::Item::Via(via)));
            let asked = rules.ask(Constraint::HoleToHole, new, Some(via.1), None).least().max(1);
            // Rings that just overlap would be joined by a thin neck.
            let apart = (asked + (via.0.drill + drill.hole) / 2).max((via.0.size + drill.size) / 2);
            via.0.at.distance(at) < apart as f64
        })
    }

    pub(super) fn go_on_layer(&mut self, layer: LayerId) {
        let net = self.pen.net;
        let widths = sizes::widths(&self.world, net, layer, self.start_of_head());
        let width = match (self.options.width, self.options.mode) {
            (None, _) => widths.usual,
            (Some(width), Mode::Mark) => width,
            (Some(width), _) => widths.nearest(width),
        };
        self.take_up(Pen { net, width, layer });
    }

    pub(super) fn take_up(&mut self, pen: Pen) {
        self.pen = pen;
        self.neck = Neck::new(&self.world, pen, self.options.corners);
        self.room = Room::new(self.world.clone(), Tool::Track(pen), self.options.corners);
    }

    /// Another width from the start of the head on, or the one the rules prefer. Other modes than
    /// [`Mode::Mark`] keep it within what the rules allow; [`Self::width`] says what it has become.
    pub fn set_width(&mut self, width: Option<Nm>) -> Preview {
        self.options.width = width.map(|width| width.max(1));
        self.go_on_layer(self.pen.layer);
        self.again()
    }

    /// Another size and hole for the vias from here on, or those the rules prefer.
    pub fn set_via(&mut self, via: Option<(Nm, Nm)>) -> Preview {
        self.options.via = via;
        self.fit_via_to(self.pointer);
        self.again()
    }

    /// What the rules allow and prefer at the start of the head.
    pub fn widths(&self) -> sizes::Widths {
        sizes::widths(&self.world, self.pen.net, self.pen.layer, self.start_of_head())
    }

    /// What to do about things in the way, from here on.
    pub fn set_mode(&mut self, mode: Mode) -> Preview {
        self.options.mode = mode;
        self.go_on_layer(self.pen.layer);
        self.again()
    }

    /// How the legs meet, from here on.
    pub fn set_corners(&mut self, corners: Corners) -> Preview {
        self.options.corners = corners;
        self.take_up(self.pen);
        if let Some(tool) = self.via_room.take().map(|room| *room.tool()) {
            self.via_room = Some(Room::new(self.world.clone(), tool, corners));
        }
        self.again()
    }

    /// How far from a thing the pointer may be and still mean it, and the grid for where there is nothing. The
    /// zoom changes both, so they hold from the next move on.
    pub fn set_aim(&mut self, reach: Nm, grid: Grid) {
        (self.options.reach, self.options.grid) = (reach, grid);
    }

    /// Whether an old way goes when the new one takes its place.
    pub fn set_loop_removal(&mut self, is_on: bool) {
        self.options.removes_loops = is_on;
    }
}

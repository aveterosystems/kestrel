//! Several nets on their way together. First their pads are picked, in a box or one by one; then their tracks follow
//! the pointer side by side, clicks fix them, and they are laid as one step.

use ecad_edit::Outcome;
use ecad_model::{LayerId, NetId, Nm, Point, Rect};
use ecad_render::Item;
use ecad_route::{BusEnd, BusRoute, Fixed, Options, Preview, bus_end_at, bus_ends_in};
use gpui::Context;

use super::{
    UnderWay,
    pair::added,
    picture::{drawn, picture, without},
    ready::Wish,
};
use crate::{
    drawings::DrawingId,
    workspace::{Selection, Workspace},
};

/// How much one press of a key changes the gap where the board has no grid.
const STEP: Nm = 50_000;

/// Several nets that are being laid, and what the router said of them last.
pub(super) struct BusTrack {
    pub route: BusRoute,
    pub preview: Preview,
    /// The board without what they push aside.
    pub hidden: Option<Outcome>,
}

impl BusTrack {
    /// The layer they go on with after the next click.
    pub(super) fn layer_to_come(&self) -> LayerId {
        self.route.next_layer().unwrap_or(self.route.layer())
    }
}

impl Workspace {
    /// Whether a drag draws a box round the pads to start from.
    pub(crate) fn picks_pads(&self) -> bool {
        self.tool == "multi" && !self.routing.is_under_way()
    }

    /// Takes a pad, a via or the end of a track up for routing, or puts it back. Beside them, a click starts.
    pub(super) fn click_for_bus(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else {
            self.routing.wish = Some(Wish::Bus(at));
            return;
        };
        let (reach, _) = self.aim(cx);
        let Some(end) = bus_end_at(&world, at, reach, self.active_layer()) else {
            return match self.routing.picked.is_empty() {
                true => self.flash("Click a pad, or drag a box over several.", cx),
                false => self.start_bus(at, cx),
            };
        };
        let picked = &mut self.routing.picked;
        // Another pad of the same net takes the place of the one before.
        let is_known = picked.contains(&end);
        picked.retain(|other| other.net != end.net);
        if !is_known {
            picked.push(end);
        }
        cx.notify();
    }

    /// Picks what a box holds of nets that are still open, and starts with it.
    pub(crate) fn box_for_bus(&mut self, area: Rect, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else {
            self.routing.wish = Some(Wish::BusBox(area, at));
            return;
        };
        let mut found = bus_ends_in(&world, area, self.active_layer());
        if let Some(connections) = self.current_connections() {
            let open = connections.state.nets_to_route(found.iter().map(|end| end.net));
            found.retain(|end| open.contains(&end.net));
        }
        let is_new = |end: &BusEnd| !self.routing.picked.iter().any(|other| other.net == end.net);
        found.retain(is_new);
        self.routing.picked.extend(found);
        if self.routing.picked.is_empty() {
            return self.flash("No pads with connections left to route here.", cx);
        }
        self.start_bus(at, cx);
    }

    fn start_bus(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else { return };
        let (reach, grid) = self.aim(cx);
        let choices = &self.settings.routing;
        let options = Options {
            mode: choices.mode,
            corners: choices.corners,
            width: self.routing.chosen.bus.0,
            gap: self.routing.chosen.bus.1,
            via: self.routing.chosen.via,
            reach,
            grid,
            ..Options::on(self.active_layer())
        };
        let route = match BusRoute::start(world, &self.routing.picked, at, options) {
            Ok(route) => route,
            // What was picked stays, so that another can be added or one of them put back.
            Err(why) => return self.flash(why.to_string(), cx),
        };
        self.routing.picked.clear();
        self.pointer.clicked = Some((DrawingId::Board, at));
        self.select(Selection::Nothing, false, cx);
        let bus = BusTrack {
            preview: route.preview(),
            route,
            hidden: None,
        };
        self.routing.now = Some(UnderWay::Bus(Box::new(bus)));
        self.show_layer_of_track();
        self.follow_pointer(at, cx);
    }

    pub(super) fn fix_bus(&mut self, at: Point, cx: &mut Context<Self>) {
        self.follow_pointer(at, cx);
        let mut fixed = Fixed::Nothing;
        self.change_bus(cx, |route| {
            fixed = route.fix();
            if fixed == Fixed::GoesOn {
                route.move_to(at);
            }
        });
        match fixed {
            Fixed::Arrived => self.lay_bus(cx),
            Fixed::GoesOn => {}
            Fixed::Nothing => self.flash("Not enough room for all tracks.", cx),
        }
    }

    /// Lays what clicks have fixed, as one step.
    pub(super) fn lay_bus(&mut self, cx: &mut Context<Self>) {
        let Some(UnderWay::Bus(bus)) = self.routing.now.take() else {
            return;
        };
        match bus.route.command() {
            Some(command) => {
                let laid = picture(&[&added(&command)], 0, &[]);
                self.lay(&command, laid, cx);
            }
            None => self.nothing_under_way(cx),
        }
    }

    /// Takes back the last click. With none left, the nets are given up.
    pub(super) fn take_back_bus(&mut self, cx: &mut Context<Self>) {
        let mut is_back = false;
        self.change_bus(cx, |route| is_back = route.take_back());
        if !is_back {
            self.stop_routing(cx);
        }
    }

    pub(super) fn follow_bus(&mut self, at: Point, cx: &mut Context<Self>) {
        let (reach, grid) = self.aim(cx);
        self.change_bus(cx, |route| {
            route.set_aim(reach, grid);
            route.move_to(at);
        });
    }

    /// Does something to the nets on their way, and shows what comes of it.
    pub(super) fn change_bus(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut BusRoute)) {
        let Some(UnderWay::Bus(bus)) = &mut self.routing.now else {
            return;
        };
        change(&mut bus.route);
        let before = std::mem::replace(&mut bus.preview, bus.route.preview());
        if bus.preview.replaced != before.replaced {
            bus.hidden = without(self.editing.history().board(), &bus.preview.replaced);
            self.editing.version += 1;
            self.patch_board(cx);
        }
        self.show_layer_of_track();
        cx.notify();
    }

    /// Another width for all tracks and gap between them, or those of the rules.
    pub(super) fn choose_bus(&mut self, width: Option<Nm>, gap: Option<Nm>, cx: &mut Context<Self>) {
        self.routing.chosen.bus = (width, gap);
        self.change_bus(cx, |route| {
            if route.options().width != width {
                route.set_width(width);
            }
            if route.options().gap != gap {
                route.set_gap(gap);
            }
        });
        cx.notify();
    }

    /// Brings the tracks a step of the grid closer together or further apart, but no closer than the rules allow.
    pub(super) fn step_gap(&mut self, wider: bool, cx: &mut Context<Self>) {
        let Some(bus) = self.routing.bus() else { return };
        let step = Some(self.aim(cx).1).filter(|&grid| grid > 0).unwrap_or(STEP);
        let now = bus.route.gap();
        let gap = if wider { now + step } else { now - step };
        self.choose_gap((gap > 0).then_some(gap), cx);
    }

    pub(super) fn choose_gap(&mut self, gap: Option<Nm>, cx: &mut Context<Self>) {
        self.choose_bus(self.routing.chosen.bus.0, gap, cx);
        let Some(now) = self.routing.bus().map(|bus| bus.route.gap()) else {
            return;
        };
        self.routing.chosen.bus.1 = gap.map(|_| now);
        let words = self.unit().full(now as f64, 3);
        match gap {
            Some(gap) if gap > now => self.flash(format!("No room for that gap. It stays {words}."), cx),
            Some(gap) if gap == now => self.flash(format!("Gap: {words}."), cx),
            _ => self.flash(format!("Gap: {words}, the least the rules allow."), cx),
        }
    }

    /// The pads that are picked, to outline before any track leaves them.
    pub(crate) fn picked_pads(&self) -> impl Iterator<Item = Item> {
        self.routing.picked.iter().map(|end| drawn(end.item))
    }

    /// The nets that are picked or on their way together, in the order of their tracks once they have one.
    pub(crate) fn nets_together(&self) -> Vec<NetId> {
        match self.routing.bus() {
            Some(bus) => bus.route.nets().to_vec(),
            None => self.routing.picked.iter().map(|end| end.net).collect(),
        }
    }
    /// Their names in that order, for the panel and beside the pointer.
    pub(super) fn names_together(&self) -> String {
        let nets = self.nets_together();
        let names: Vec<String> = nets.iter().map(|net| self.design.net_name(*net)).collect();
        names.join(", ")
    }
}

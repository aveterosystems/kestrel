//! A track on its way: it follows the pointer, and clicks fix it.

use ecad_edit::Outcome;
use ecad_model::{Grid, LayerId, Nm, Point};
use ecad_route::{Clash, ClashKind, Fixed, Laid, Preview, Route};
use gpui::{App, Context};

use super::{UnderWay, picture::without};
use crate::workspace::Workspace;

/// A track that is being laid, and what the router said of it last.
pub(super) struct Track {
    pub route: Route,
    pub preview: Preview,
    /// What keeps it from the pointer, or what it runs into.
    pub in_the_way: Vec<Clash>,
    /// Where its net is still open.
    pub targets: Vec<Point>,
    /// The board without what it pushes aside.
    pub hidden: Option<Outcome>,
}

impl Track {
    pub(super) fn new(route: Route) -> Self {
        Self {
            preview: route.preview(),
            route,
            in_the_way: vec![],
            targets: vec![],
            hidden: None,
        }
    }

    /// The layer it goes on with after the next click.
    pub(super) fn layer_to_come(&self) -> LayerId {
        self.route.next_layer().unwrap_or(self.route.layer())
    }
}

impl Workspace {
    /// How near to a thing the pointer has to be to mean it, and the grid for where there is nothing.
    pub(super) fn aim(&self, cx: &App) -> (Nm, Grid) {
        let near = self.board_canvas.read(cx).drawer().near();
        (near as Nm, self.grid())
    }

    /// Takes whatever is being laid or dragged to the pointer.
    pub(crate) fn follow_pointer(&mut self, at: Point, cx: &mut Context<Self>) {
        let (reach, grid) = self.aim(cx);
        match &mut self.routing.now {
            Some(UnderWay::Track(track)) => {
                track.route.set_aim(reach, grid);
                let before = std::mem::take(&mut track.preview.replaced);
                track.preview = track.route.move_to(at);
                track.in_the_way = track.route.in_the_way();
                self.hide_pushed(&before, cx);
            }
            Some(UnderWay::Drag(_)) => self.drag_on(at, cx),
            Some(UnderWay::Pair(_)) => self.follow_pair(at, cx),
            Some(UnderWay::Bus(_)) => self.follow_bus(at, cx),
            Some(UnderWay::Tune(_)) => self.follow_tune(at, cx),
            Some(UnderWay::Search(_)) => {}
            None => {
                self.aim_via(at, cx);
                self.aim_test_point(at, cx);
            }
        }
        self.work_out_kept(cx);
        cx.notify();
    }

    /// A click with one of the tools. `by_itself` asks for the rest of the track.
    pub(crate) fn click_to_lay(&mut self, at: Point, by_itself: bool, cx: &mut Context<Self>) {
        match self.routing.now {
            None if self.tool == "via" => self.place_via(at, cx),
            None if self.tool == "testpoint" => self.click_test_point(at, cx),
            None if self.tool == "pair" => self.start_pair(at, cx),
            None if self.tool == "multi" => self.click_for_bus(at, cx),
            None if self.tool == "tune" => self.start_tune(at, cx),
            None => self.start_track(at, cx),
            Some(UnderWay::Track(_)) if by_itself => self.finish_by_itself(cx),
            Some(UnderWay::Track(_)) => self.fix_track(at, cx),
            Some(UnderWay::Pair(_)) => self.fix_pair(at, cx),
            Some(UnderWay::Bus(_)) => self.fix_bus(at, cx),
            Some(UnderWay::Tune(_)) => self.lay_tune(cx),
            Some(_) => {}
        }
    }

    fn fix_track(&mut self, at: Point, cx: &mut Context<Self>) {
        self.follow_pointer(at, cx);
        let mut fixed = Fixed::Nothing;
        let lays_all = self.settings.routing.lay_last_leg;
        self.change_track(cx, |route| {
            fixed = if lays_all {
                route.fix()
            } else {
                route.fix_but_last_leg()
            };
            if fixed == Fixed::GoesOn {
                route.move_to(at);
            }
        });
        match fixed {
            Fixed::Arrived => self.lay_track(true, cx),
            Fixed::GoesOn => {}
            Fixed::Nothing => {
                let track = self.routing.track();
                let is_outside = |clash: &Clash| clash.kind == ClashKind::Outside;
                if track.is_some_and(|track| track.in_the_way.iter().any(is_outside)) {
                    self.flash("Outside the board.", cx);
                }
            }
        }
    }

    /// Ends the track where the pointer is.
    pub(crate) fn end_track_here(&mut self, cx: &mut Context<Self>) {
        if self.routing.pair().is_some() {
            return self.lay_pair(cx);
        }
        if self.routing.bus().is_some() {
            return self.lay_bus(cx);
        }
        let mut has_arrived = false;
        self.change_track(cx, |route| has_arrived = route.fix() == Fixed::Arrived);
        self.lay_track(has_arrived, cx);
    }

    /// The same for a double click, whose first click has fixed the end already. It may also have started the
    /// track, or arrived.
    pub(crate) fn end_track_by_click(&mut self, cx: &mut Context<Self>) {
        let has_any = |track: &Track| track.preview.fixed != Laid::default();
        if self.routing.track().is_some_and(has_any) {
            self.end_track_here(cx);
        }
    }

    /// Takes back the last click. The first one is where the track started, and then there is none any more.
    pub(super) fn take_back_leg(&mut self, cx: &mut Context<Self>) {
        if self.routing.pair().is_some() {
            return self.take_back_pair(cx);
        }
        if self.routing.bus().is_some() {
            return self.take_back_bus(cx);
        }
        let mut is_back = false;
        self.change_track(cx, |route| is_back = route.take_back());
        if !is_back {
            self.stop_routing(cx);
        }
    }

    /// Does something to the track on its way, and shows what comes of it.
    pub(super) fn change_track(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Route)) {
        if let Some(UnderWay::Track(track)) = &mut self.routing.now {
            change(&mut track.route);
            let before = std::mem::take(&mut track.preview.replaced);
            track.preview = track.route.preview();
            track.in_the_way = track.route.in_the_way();
            self.hide_pushed(&before, cx);
            self.show_layer_of_track();
            self.work_out_kept(cx);
            cx.notify();
        }
    }

    /// Draws the board without what the track pushes aside, when that has changed.
    fn hide_pushed(&mut self, before: &[ecad_edit::Item], cx: &mut Context<Self>) {
        let Some(UnderWay::Track(track)) = &mut self.routing.now else {
            return;
        };
        if track.preview.replaced == before {
            return;
        }
        track.hidden = without(self.editing.history().board(), &track.preview.replaced);
        self.editing.version += 1;
        self.patch_board(cx);
    }

    /// Goes to another layer with the next click. False when no track is on its way.
    pub(crate) fn take_track_to(&mut self, layer: LayerId, cx: &mut Context<Self>) -> bool {
        let through = self.settings.routing.through;
        let is_on_its_way = self.routing.has_corners();
        self.change_track(cx, |route| {
            route.change_layer(layer, through);
        });
        self.change_pair(cx, |route| {
            route.change_layer(layer, through);
        });
        self.change_bus(cx, |route| {
            route.change_layer(layer, through);
        });
        if is_on_its_way {
            self.tell_if_refused(layer, cx);
        }
        is_on_its_way
    }

    /// The layer being worked on is that of the track.
    pub(crate) fn show_layer_of_track(&mut self) {
        let layer = self.routing.layer_to_come();
        if let Some(layer) = layer.and_then(|layer| self.design.copper_at(layer)) {
            self.board_shows.layer = layer;
            if let Some(seen) = self.board_shows.seen.get_mut(layer) {
                *seen = true;
            }
        }
    }

    /// Looks up where the net is still open, if that is known for the board as it is.
    pub(super) fn find_targets(&mut self) {
        let connections = self.current_connections().cloned();
        if let (Some(UnderWay::Track(track)), Some(connections)) = (&mut self.routing.now, connections) {
            track.targets = track.route.targets(&connections.state);
        }
    }
}

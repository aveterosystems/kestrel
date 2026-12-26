//! Where a track starts: on copper, or at an end of a connection that is still to route.

use ecad_connect::ItemId;
use ecad_model::{LayerId, NetId, Point};
use ecad_render::Item;
use ecad_route::{Options, Route};
use gpui::{App, Context};

use super::{UnderWay, ready::Wish, way::Track};
use crate::{
    drawings::DrawingId,
    editing::places::distance,
    workspace::{Selection, Workspace},
};

/// A place to start, and the layer to look on first.
struct Start {
    at: Point,
    layer: LayerId,
    /// The net it has to be on, where that is known.
    net: Option<NetId>,
}

impl Workspace {
    pub(super) fn start_track(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else {
            self.routing.wish = Some(Wish::Track(at));
            return;
        };
        let Some(start) = self.start_near(at, cx) else {
            return self.flash("Start on a pad, via or track.", cx);
        };
        let (reach, grid) = self.aim(cx);
        let choices = &self.settings.routing;
        let options = Options {
            mode: choices.mode,
            corners: choices.corners,
            via: self.routing.chosen.via,
            reach,
            grid,
            ..Options::on(start.layer)
        };
        let mut route = match Route::start(world, start.at, options) {
            Ok(route) => route,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        let net = route.net();
        if start.net.is_some_and(|wanted| wanted != net) {
            return self.flash("Start on a pad, via or track.", cx);
        }
        if let Some(width) = self.routing.chosen.width_for(net) {
            route.set_width(Some(width));
        }
        // Its net lights up from there.
        self.pointer.clicked = Some((DrawingId::Board, start.at));
        let lit = if net == NetId::NONE {
            Selection::Nothing
        } else {
            Selection::Net(net)
        };
        self.select(lit, false, cx);
        self.routing.now = Some(UnderWay::Track(Box::new(Track::new(route))));
        self.find_targets();
        self.show_layer_of_track();
        self.follow_pointer(at, cx);
    }

    /// A pad, via or track comes first, then a connection still to route, and then a copper area, which lies under
    /// everything.
    fn start_near(&self, at: Point, cx: &App) -> Option<Start> {
        let layer = self.active_layer();
        let here = Start { at, layer, net: None };
        if self.copper_to_start_on(at, cx).is_some() {
            return Some(here);
        }
        let on_area = !self.board_canvas.read(cx).drawer().copper_at(at).is_empty();
        self.connection_near(at, cx).or(on_area.then_some(here))
    }

    /// The pad, via or track at a place.
    pub(crate) fn copper_to_start_on(&self, at: Point, cx: &App) -> Option<Item> {
        let under = self.board_canvas.read(cx).drawer().copper_at(at);
        let is_area = |item: &Item| matches!(item, Item::Zone(_) | Item::PartZone(..));
        under.into_iter().find(|item| !is_area(item))
    }

    /// The nearer end of the connection still to route that is under the pointer, if they are on show.
    fn connection_near(&self, at: Point, cx: &App) -> Option<Start> {
        let near = self.board_canvas.read(cx).drawer().near();
        let connections = self
            .current_connections()
            .filter(|_| self.board_shows.extras.contains("ratsnest"))?;
        let lines = connections
            .state
            .lines()
            .map(|line| (distance(at, line.from.at, line.to.at), line));
        let (_, line) = lines
            .filter(|(far, _)| *far <= near)
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let ends = [line.from, line.to];
        let end = ends
            .into_iter()
            .min_by(|a, b| at.distance(a.at).total_cmp(&at.distance(b.at)))?;
        Some(Start {
            at: end.at,
            layer: self.layer_to_start_on(end.item),
            net: Some(line.net),
        })
    }

    /// The layer being worked on if the thing is there, and otherwise one that it is on.
    fn layer_to_start_on(&self, item: ItemId) -> LayerId {
        let board = &self.design.board;
        let active = self.active_layer();
        match item {
            ItemId::Track(n) => board.tracks.get(n).map_or(active, |track| track.layer),
            ItemId::Shape(n) => board.shapes.get(n).map_or(active, |shape| shape.layer),
            // A route that starts on a pad or via goes to its layer by itself.
            _ => active,
        }
    }

    pub(super) fn active_layer(&self) -> LayerId {
        let copper = &self.design.facts.copper;
        copper.get(self.board_shows.layer).copied().unwrap_or(LayerId(0))
    }
}

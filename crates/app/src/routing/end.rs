//! Putting a track on the board, and giving up what is on its way.

use std::sync::atomic::Ordering;

use ecad_edit::{Change, Command};
use ecad_render::Laying;
use gpui::Context;

use super::{UnderWay, picture::picture};
use crate::workspace::{Selection, Workspace};

impl Workspace {
    /// Lays what clicks have fixed, as one step. `has_arrived` when it ends on something of its net.
    pub(super) fn lay_track(&mut self, has_arrived: bool, cx: &mut Context<Self>) {
        let Some(UnderWay::Track(track)) = self.routing.now.take() else {
            return;
        };
        match track.route.command() {
            Some(command) => {
                let laid = picture(&[&track.preview.fixed], 0, &[]);
                self.lay(&command, laid, cx);
                self.routing.tell = has_arrived.then(|| track.route.net());
            }
            None => self.nothing_under_way(cx),
        }
        self.put_light_out(cx);
    }

    /// The net of the track is not lit any more. Where someone has clicked stays known, for what comes next.
    pub(super) fn put_light_out(&mut self, cx: &mut Context<Self>) {
        let clicked = self.pointer.clicked.take();
        self.select(Selection::Nothing, false, cx);
        self.pointer.clicked = clicked;
    }

    /// Puts copper on the board, and keeps its picture until the board is drawn with it.
    pub(super) fn lay(&mut self, command: &Command, picture: Laying, cx: &mut Context<Self>) -> Option<Change> {
        let change = self.edit(command, cx);
        match change {
            Some(_) => self.routing.landed = Some((self.editing.version, picture.into())),
            None => self.nothing_under_way(cx),
        }
        change
    }

    /// Ends whatever is on its way: a track is laid as far as clicks have fixed it, and what is dragged goes back.
    pub(crate) fn stop_routing(&mut self, cx: &mut Context<Self>) {
        self.stop_search();
        (self.routing.wish, self.routing.via, self.routing.test_point) = (None, None, None);
        self.routing.picked.clear();
        match self.routing.now {
            None => {}
            Some(UnderWay::Track(_)) => self.lay_track(false, cx),
            Some(UnderWay::Pair(_)) => self.lay_pair(cx),
            Some(UnderWay::Bus(_)) => self.lay_bus(cx),
            Some(UnderWay::Tune(_)) => {
                self.routing.now = None;
                self.put_light_out(cx);
                self.nothing_under_way(cx);
            }
            Some(UnderWay::Search(_)) => self.lay_before_search(cx),
            Some(UnderWay::Drag(_)) => {
                if self.router_is_held() {
                    // The button is still down, and drags nothing any more.
                    self.drag = None;
                }
                self.routing.now = None;
                self.nothing_under_way(cx);
            }
        }
    }

    pub(super) fn stop_search(&mut self) {
        if let Some(UnderWay::Search(search)) = &self.routing.now {
            search.stop.store(true, Ordering::Relaxed);
        }
    }

    /// One step out for Escape or the right button. False when there is only the tool left to put away.
    pub(crate) fn step_out(&mut self, cx: &mut Context<Self>) -> bool {
        let is_searching = matches!(self.routing.now, Some(UnderWay::Search(_)));
        if is_searching {
            // The track is given back as it was as soon as the search has seen this.
            self.stop_search();
            return true;
        }
        let is_waiting = self.routing.wish.is_some() || !self.routing.picked.is_empty();
        let had_any = self.routing.is_under_way() || is_waiting;
        if had_any {
            self.stop_routing(cx);
        }
        had_any
    }

    /// Draws the board as it is, and works out what had to wait.
    pub(super) fn nothing_under_way(&mut self, cx: &mut Context<Self>) {
        self.editing.version += 1;
        self.patch_board(cx);
        self.catch_up(cx);
        self.refill_next(cx);
        cx.notify();
    }

    /// The track whose net was to be told of is not what was done last any more.
    pub(crate) fn say_nothing_of_net(&mut self) {
        self.routing.tell = None;
    }

    /// It is known again what is joined.
    pub(crate) fn connections_followed(&mut self, cx: &mut Context<Self>) {
        self.find_targets();
        let (Some(net), Some(connections)) = (self.routing.tell.take(), &self.connections) else {
            return;
        };
        let note = match connections.missing_on(net) {
            0 => "Net complete.".to_owned(),
            1 => "Connected. 1 left on this net.".to_owned(),
            left => format!("Connected. {left} left on this net."),
        };
        self.flash(note, cx);
    }
}

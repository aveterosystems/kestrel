//! The commands of the tools that lay copper, and their keys. Most of them mean something only while a track is on
//! its way, so they may share keys with the commands for everything else.

use ecad_model::Nm;
use ecad_route::Mode;
use gpui::{Context, Window};

use super::{
    UnderWay,
    choices::{CORNERS, MODES, RoutingChoices, STYLES, THROUGH, TUNED, after},
    drag::Taking,
    shading::CLEARANCES,
};
use crate::{layout::Panel, workspace::Workspace};

/// What a key can do only while a track is on its way.
const ON_THE_WAY: [&str; 7] = ["turn", "vianext", "width", "takeback", "finish", "endhere", "layerlist"];
/// Of those, what a key can do for a pair and for several nets as well.
const FOR_PAIRS: [&str; 4] = ["vianext", "takeback", "endhere", "layerlist"];
/// What a key can do only while several nets are on their way together.
const FOR_BUSES: [&str; 3] = ["gapless", "gapmore", "gapleast"];
/// What a key can do only while bends are on their way.
const WHILE_TUNING: [&str; 4] = ["spacingless", "spacingmore", "amplitudeless", "amplitudemore"];

impl Workspace {
    /// Whether the keys of the tools that lay copper count now.
    pub(crate) fn has_routing_keys(&self) -> bool {
        self.lays_copper() || self.drags_until_click()
    }

    /// Why nothing can be laid now, or nothing can be done to the track on its way. `None` for every other command.
    pub(crate) fn why_not_route(&self, id: &str) -> Option<String> {
        let is_tool = matches!(
            id,
            "route" | "via" | "testpoint" | "drag" | "breaktrack" | "pair" | "multi" | "tune"
        );
        if let Some(why) = self.why_locked().filter(|_| is_tool) {
            return Some(why.into());
        }
        if is_tool && !self.design.has_board {
            return Some("No board open.".into());
        }
        if is_tool && let Err(why) = &self.design.demands.board {
            return Some(why.clone());
        }
        let has_any = || self.thing_to_drag().is_some() || self.part_to_drag().is_some();
        if id == "drag" && (!self.can_edit() || !has_any()) {
            return Some("Point at or select a part, or a track or via that isn't in a group.".into());
        }
        if id == "breaktrack" && (!self.can_edit() || self.track_to_break().is_none()) {
            return Some("Point at or select a straight track that isn't in a group.".into());
        }
        let does_more = self.routing.has_corners() && FOR_PAIRS.contains(&id);
        if ON_THE_WAY.contains(&id) && self.routing.track().is_none() && !does_more {
            return Some("Start a track first.".into());
        }
        if FOR_BUSES.contains(&id) && self.routing.bus().is_none() {
            return Some("Start routing several nets first.".into());
        }
        if WHILE_TUNING.contains(&id) && self.routing.tuning().is_none() {
            return Some("Start tuning first.".into());
        }
        None
    }

    /// Why vias are of one kind only, whatever is chosen. `None` when there is a choice.
    pub(super) fn why_one_kind_of_via(&self) -> Option<&'static str> {
        (self.design.facts.copper.len() <= 2).then_some("Two-layer boards only have through vias.")
    }

    pub(crate) fn is_routing_choice(&self, id: &str) -> bool {
        let mode = self.settings.routing.mode;
        matches!(
            (id, mode),
            ("walk", Mode::WalkAround) | ("push", Mode::Push) | ("stopat", Mode::Stop) | ("mark", Mode::Mark)
        )
    }

    /// Runs a command of the tools that lay copper. False when it is not one.
    pub(crate) fn run_routing(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match id {
            "walk" => self.set_mode(Mode::WalkAround, cx),
            "push" => self.set_mode(Mode::Push, cx),
            "stopat" => self.set_mode(Mode::Stop, cx),
            "mark" => self.set_mode(Mode::Mark, cx),
            "mode" => {
                let (mode, name) = after(MODES, self.settings.routing.mode);
                self.set_mode(mode, cx);
                self.flash(format!("Obstacles: {}.", name.to_lowercase()), cx);
            }
            "corners" if self.tool == "tune" => {
                let (style, name) = after(STYLES, self.settings.routing.style);
                self.choose_routing(cx, |choices| choices.style = style);
                self.flash(format!("Bends: {}.", name.to_lowercase()), cx);
            }
            "tunewhat" => {
                let (skew, name) = after(TUNED, self.settings.routing.skew);
                self.choose_routing(cx, |choices| choices.skew = skew);
                self.flash(format!("On a pair: {}.", name.to_lowercase()), cx);
            }
            "spacingless" => self.step_bends(false, false, cx),
            "spacingmore" => self.step_bends(false, true, cx),
            "amplitudeless" => self.step_bends(true, false, cx),
            "amplitudemore" => self.step_bends(true, true, cx),
            "gapless" => self.step_gap(false, cx),
            "gapmore" => self.step_gap(true, cx),
            "gapleast" => self.choose_gap(None, cx),
            "corners" => {
                let (corners, name) = after(CORNERS, self.settings.routing.corners);
                self.choose_routing(cx, |choices| choices.corners = corners);
                self.flash(format!("Corners: {}.", name.to_lowercase()), cx);
            }
            "viakind" => {
                if let Some(why) = self.why_one_kind_of_via() {
                    self.flash(why, cx);
                    return true;
                }
                if self.tool == "via" {
                    return self.next_span(cx);
                }
                let (through, name) = after(THROUGH, self.settings.routing.through);
                self.choose_routing(cx, |choices| choices.through = through);
                self.flash(format!("Vias: {}.", name.to_lowercase()), cx);
            }
            "clearances" => {
                let (shown, name) = after(CLEARANCES, self.settings.routing.clearance.shown);
                self.choose_routing(cx, |choices| choices.clearance.shown = shown);
                self.flash(format!("Clearance: {}.", name.to_lowercase()), cx);
            }
            "turn" => self.change_track(cx, |route| {
                route.switch_posture();
            }),
            "vianext" => self.step_layer(1, cx),
            // The via tool's key while tracks are on their way puts a via in, as in KiCad, and goes on.
            "via" if self.routing.has_corners() => self.step_layer(1, cx),
            "layerlist" => self.open_layer_list(window, cx),
            "topcopper" => self.go_to_outer_layer(true, cx),
            "bottomcopper" => self.go_to_outer_layer(false, cx),
            "width" => self.next_width(cx),
            // While a track is on its way, its last click is what was done last.
            "takeback" => self.take_back_leg(cx),
            "undo" if self.routing.has_corners() => self.take_back_leg(cx),
            "finish" => self.finish_by_itself(cx),
            "endhere" => self.end_track_here(cx),
            "routeoptions" => {
                self.change_layout(cx, |layout| layout.show(Panel::Props, true));
                self.type_size(window, cx);
            }
            "drag" => {
                if let Some((thing, at)) = self.thing_to_drag() {
                    self.drag_with_router(thing, at, Taking::Carried, cx);
                } else if let Some(part) = self.part_to_drag() {
                    self.carry_with_tracks(part, cx);
                }
            }
            "breaktrack" => {
                if let Some((track, at)) = self.track_to_break() {
                    self.break_track(track, at, cx);
                }
            }
            _ => return false,
        }
        true
    }

    /// Escape, and Enter while something is dragged. True when that meant something. Other keys run commands.
    pub(crate) fn routing_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        match chord {
            "Escape" => self.step_out(cx),
            "Enter" if self.drags_until_click() => {
                self.land_drag(cx);
                true
            }
            _ => false,
        }
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.choose_routing(cx, |choices| choices.mode = mode);
    }

    /// Changes how tracks and vias are laid, from here on.
    pub(crate) fn choose_routing(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut RoutingChoices)) {
        change(&mut self.settings.routing);
        self.save_settings_soon(cx);
        let choices = self.settings.routing;
        self.change_track(cx, |route| {
            if route.options().mode != choices.mode {
                route.set_mode(choices.mode);
            }
            if route.options().corners != choices.corners {
                route.set_corners(choices.corners);
            }
        });
        self.change_pair(cx, |route| {
            if route.options().mode != choices.mode {
                route.set_mode(choices.mode);
            }
            if route.options().corners != choices.corners {
                route.set_corners(choices.corners);
            }
        });
        self.change_bus(cx, |route| {
            if route.options().mode != choices.mode {
                route.set_mode(choices.mode);
            }
            if route.options().corners != choices.corners {
                route.set_corners(choices.corners);
            }
        });
        self.retune(cx);
        let to_come = self.routing.track().and_then(|track| track.route.next_layer());
        if let Some(layer) = to_come {
            // The via that was to lead there may be of another kind now.
            self.take_track_to(layer, cx);
        }
        cx.notify();
    }

    /// The narrowest width, the usual one and the widest, one after the other.
    fn next_width(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.routing.track() else { return };
        let (widths, now) = (track.route.widths(), track.route.width());
        let mut all = vec![widths.least, widths.usual];
        all.extend(widths.most);
        // Without a rule for it, the narrowest is none that anyone would want.
        all.retain(|&width| width > 1);
        let wider = all.iter().copied().find(|&width| width > now);
        self.set_track_width(Some(wider.or(all.first().copied()).unwrap_or(now)), cx);
    }

    /// Another width from the last click on, or the usual one. The next track of this net begins with it, or that of
    /// any net when it was chosen before one was on its way.
    pub(super) fn set_track_width(&mut self, width: Option<Nm>, cx: &mut Context<Self>) {
        let mut now = width.map(|width| (None, width));
        let is_for_all = matches!(self.routing.chosen.width, Some((None, _)));
        self.change_track(cx, |route| {
            route.set_width(width);
            now = width.map(|_| ((!is_for_all).then_some(route.net()), route.width()));
        });
        self.routing.chosen.width = now;
        cx.notify();
    }

    /// The next of the layers that a via placed alone can join.
    fn next_span(&mut self, cx: &mut Context<Self>) -> bool {
        let (all, now) = (self.spans_to_choose(), self.span_to_come().map(|(span, _)| span));
        let at = all.iter().position(|span| Some(*span) == now).unwrap_or(0);
        if let Some(&next) = all.get((at + 1) % all.len().max(1)) {
            self.choose_span(next, cx);
            self.flash(format!("Joins: {}.", self.name_of_next_span()), cx);
        }
        true
    }

    /// Whether the search for a way can be stopped.
    pub(super) fn is_searching(&self) -> bool {
        matches!(self.routing.now, Some(UnderWay::Search(_)))
    }
}

//! How tracks and vias are laid and made longer.

use gpui::Context;

use super::{
    Group, Row,
    rows::{Of, sliding},
};
use crate::{
    figures,
    routing::{CLEARANCES, CORNERS, MODES, RoutingChoices, STYLES, THROUGH, TUNED},
    widgets::slider,
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn routing_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let (now, usual) = (self.settings.routing, RoutingChoices::default());
        let mode = self.tile_row(
            ("obstacles", "At obstacles"),
            &MODES,
            figures::at_obstacle,
            Of {
                now: now.mode,
                usual: usual.mode,
                set: |this, mode, cx| this.choose_routing(cx, |choices| choices.mode = mode),
            },
            cx,
        );
        let corners = self.tile_row(
            ("trackCorners", "Corners"),
            &CORNERS,
            figures::track_corner,
            Of {
                now: now.corners,
                usual: usual.corners,
                set: |this, corners, cx| this.choose_routing(cx, |choices| choices.corners = corners),
            },
            cx,
        );
        let follow = self.switch_row(
            "Move tracks with parts",
            Of {
                now: !now.leave_tracks,
                usual: !usual.leave_tracks,
                set: |this, follows, cx| this.choose_routing(cx, |choices| choices.leave_tracks = !follows),
            },
            cx,
        );
        let last_leg = self.switch_row(
            "Keep the last leg on the pointer",
            Of {
                now: !now.lay_last_leg,
                usual: !usual.lay_last_leg,
                set: |this, stays, cx| this.choose_routing(cx, |choices| choices.lay_last_leg = !stays),
            },
            cx,
        );
        let through = self.tile_row(
            ("viaKind", "New vias"),
            &THROUGH,
            figures::via_kind,
            Of {
                now: now.through,
                usual: usual.through,
                set: |this, through, cx| this.choose_routing(cx, |choices| choices.through = through),
            },
            cx,
        );
        let style = self.tile_row(
            ("bends", "Bends"),
            &STYLES,
            figures::tuning_bends,
            Of {
                now: now.style,
                usual: usual.style,
                set: |this, style, cx| this.choose_routing(cx, |choices| choices.style = style),
            },
            cx,
        );
        let tuned = self.tile_row(
            ("tuned", "On a pair, tune"),
            &TUNED,
            figures::tuned_pair,
            Of {
                now: now.skew,
                usual: usual.skew,
                set: |this, skew, cx| this.choose_routing(cx, |choices| choices.skew = skew),
            },
            cx,
        );
        let inks = self.inks();
        let mut routes = self.clearance_settings(cx);
        routes.push(last_leg.found_by("look ahead click segment"));
        let clearance = now.clearance;
        vec![
            Group::new("While you route", routes).drawn(figures::clearance(
                &inks,
                clearance.shown,
                clearance.strength,
                !now.lay_last_leg,
            )),
            Group::new("Heads-up display", self.heads_up_settings(cx)).drawn(figures::heads_up(
                &inks,
                !now.hide_heads_up,
                !now.hide_gauge,
            )),
            Group::new(
                "Tracks",
                vec![mode.found_by("push shove walk around"), corners.found_by("bend angle")],
            ),
            Group::new("Moving parts", vec![follow.found_by("drag follow")])
                .drawn(figures::moved_part(&inks, !now.leave_tracks)),
            Group::new("Vias", vec![through.found_by("blind buried")]),
            Group::new("Length tuning", vec![style.found_by("meander serpentine"), tuned]),
        ]
    }

    fn heads_up_settings(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let (now, usual) = (self.settings.routing, RoutingChoices::default());
        let shown = self.switch_row(
            "Show while routing",
            Of {
                now: !now.hide_heads_up,
                usual: !usual.hide_heads_up,
                set: |this, shows, cx| this.choose_routing(cx, |choices| choices.hide_heads_up = !shows),
            },
            cx,
        );
        let gauge = self.switch_row(
            "Length gauge",
            Of {
                now: !now.hide_gauge,
                usual: !usual.hide_gauge,
                set: |this, shows, cx| this.choose_routing(cx, |choices| choices.hide_gauge = !shows),
            },
            cx,
        );
        vec![
            shown.found_by("hud heads up display corner net layer width"),
            gauge.found_by("target limits match delay"),
        ]
    }

    fn clearance_settings(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let (now, usual) = (self.settings.routing.clearance, RoutingChoices::default().clearance);
        let shown = self.seg_row(
            ("clearanceShown", "Clearance"),
            &CLEARANCES,
            Of {
                now: now.shown,
                usual: usual.shown,
                set: |this, shown, cx| this.choose_routing(cx, |choices| choices.clearance.shown = shown),
            },
            cx,
        );
        let set = |this: &mut Self, strength: f32, cx: &mut Context<Self>| {
            this.choose_routing(cx, |choices| choices.clearance.strength = strength.max(0.05));
        };
        let theme = &self.theme;
        let strength = slider(
            "clearanceStrength",
            "Strength of clearance",
            now.strength,
            true,
            theme,
            cx,
            move |this, v, _, cx| {
                set(this, v, cx);
            },
        );
        let strength = Row::new("Strength of clearance", sliding(strength)).reset(
            now.strength != usual.strength,
            cx.listener(move |this, _, _, cx| set(this, usual.strength, cx)),
        );
        vec![
            shown
                .about("Shades how far tracks have to stay from everything on their layer.")
                .found_by("boundaries hints shading"),
            strength.found_by("opacity"),
        ]
    }
}

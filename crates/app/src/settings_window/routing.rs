//! How tracks and vias are laid and made longer.

use ecad_route::Through;
use gpui::Context;

use super::{
    Group, Row,
    rows::{Of, sliding},
};
use crate::{
    routing::{CLEARANCES, CORNERS, MODES, RoutingChoices, STYLES, THROUGH, TUNED},
    widgets::slider,
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn routing_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let (now, usual) = (self.settings.routing, RoutingChoices::default());
        let mode = self.list_row(
            ("obstacles", "At obstacles"),
            MODES.map(|(mode, name)| (mode, name.to_owned())).into(),
            Of {
                now: now.mode,
                usual: usual.mode,
                set: |this, mode, cx| this.choose_routing(cx, |choices| choices.mode = mode),
            },
            cx,
        );
        let corners = self.seg_row(
            ("trackCorners", "Corners"),
            &CORNERS,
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
        let through = self.list_row::<Through>(
            ("viaKind", "New vias"),
            THROUGH.map(|(through, name)| (through, name.to_owned())).into(),
            Of {
                now: now.through,
                usual: usual.through,
                set: |this, through, cx| this.choose_routing(cx, |choices| choices.through = through),
            },
            cx,
        );
        let style = self.seg_row(
            ("bends", "Bends"),
            &STYLES,
            Of {
                now: now.style,
                usual: usual.style,
                set: |this, style, cx| this.choose_routing(cx, |choices| choices.style = style),
            },
            cx,
        );
        let tuned = self.seg_row(
            ("tuned", "On a pair, tune"),
            &TUNED,
            Of {
                now: now.skew,
                usual: usual.skew,
                set: |this, skew, cx| this.choose_routing(cx, |choices| choices.skew = skew),
            },
            cx,
        );
        vec![
            Group::new(
                "Tracks",
                vec![
                    mode.found_by("push shove walk around"),
                    corners.found_by("bend angle"),
                    follow.found_by("drag follow"),
                ],
            ),
            Group::new("Clearance while routing", self.clearance_settings(cx)),
            Group::new("Vias", vec![through.found_by("blind buried")]),
            Group::new("Length tuning", vec![style.found_by("meander serpentine"), tuned]),
        ]
    }

    fn clearance_settings(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let (now, usual) = (self.settings.routing.clearance, RoutingChoices::default().clearance);
        let shown = self.seg_row(
            ("clearanceShown", "Show"),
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
            "Strength",
            now.strength,
            true,
            theme,
            cx,
            move |this, v, _, cx| {
                set(this, v, cx);
            },
        );
        let strength = Row::new("Strength", sliding(strength)).reset(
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

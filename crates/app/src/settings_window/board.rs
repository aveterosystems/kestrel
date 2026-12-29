//! How boards show when they are opened, and what is drawn on them.

use ecad_edit::{HoleKind, MountingHole};
use gpui::Context;

use super::{
    Group, Row,
    rows::{Of, sliding},
};
use crate::{
    drawings::{net_colours::NetColourMode, shows::OtherLayers},
    outlines::{AREA_CORNERS, EDGE_SHAPES, HOLE_KINDS, OutlineChoices},
    settings::Settings,
    widgets::slider,
    workspace::Workspace,
};

const OTHERS: [(OtherLayers, &str); 5] = [
    (OtherLayers::Show, "Show"),
    (OtherLayers::Dim, "Dim"),
    (OtherLayers::Grey, "Grey"),
    (OtherLayers::Mono, "Mono"),
    (OtherLayers::Hide, "Hide"),
];

impl Workspace {
    pub(super) fn board_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let refill = self.switch_row(
            "Refill after each edit",
            Of {
                now: self.settings.refill,
                usual: true,
                set: |this, _, cx| this.switch_refilling(cx),
            },
            cx,
        );
        let colours = self.seg_row(
            ("netColours", "Net colours"),
            &NetColourMode::ALL,
            Of {
                now: self.settings.net_colours,
                usual: NetColourMode::default(),
                set: Self::set_net_colours,
            },
            cx,
        );
        let exact = self.switch_row(
            "Exact shapes",
            Of {
                now: self.settings.exact_shapes,
                usual: false,
                set: |this, exact, cx| {
                    this.settings.exact_shapes = exact;
                    this.keep_setting(cx);
                },
            },
            cx,
        );
        let mut layers = self.layers_at_first(cx);
        layers.push(
            exact
                .about("Off draws pads with square corners and thin silkscreen. The files for the board maker are the same.")
                .found_by("rounded square pad corners silkscreen width"),
        );
        let mut nets = vec![colours.found_by("ratsnest")];
        nets.extend(self.net_settings(cx));
        vec![
            Group::new("Display", layers),
            Group::new("Nets", nets),
            Group::new("Copper areas", vec![refill.found_by("zone pour")]),
            Group::new("New outlines and holes", self.outline_settings(cx)),
        ]
    }

    /// What holds for the board that is open as well, so that it can be seen.
    fn layers_at_first(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let (settings, usual) = (&self.settings, Settings::default());
        let others = self.seg_row(
            ("otherLayers", "Other layers"),
            &OTHERS,
            Of {
                now: settings.other_layers,
                usual: usual.other_layers,
                set: |this, others, cx| {
                    this.settings.other_layers = others;
                    this.board_shows.others = others;
                    this.keep_setting(cx);
                },
            },
            cx,
        );
        let set = |this: &mut Self, dimmed: f32, cx: &mut Context<Self>| {
            this.settings.dimmed = dimmed.max(0.05);
            this.board_shows.strength[4] = this.settings.dimmed;
            this.keep_setting(cx);
        };
        let dimmed = slider(
            "dimmed",
            "Other layers",
            settings.dimmed,
            true,
            &self.theme,
            cx,
            move |this, v, _, cx| {
                set(this, v, cx);
            },
        );
        let dimmed = Row::new("Strength of other layers", sliding(dimmed)).reset(
            settings.dimmed != usual.dimmed,
            cx.listener(move |this, _, _, cx| set(this, usual.dimmed, cx)),
        );
        vec![
            others.about("Every board opens like this. The layer bar changes it for now."),
            dimmed.found_by("opacity contrast"),
        ]
    }

    fn outline_settings(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let (now, usual) = (self.settings.outlines, OutlineChoices::default());
        let edge = self.list_row(
            ("boardOutline", "Board outline"),
            EDGE_SHAPES.map(|(edge, name)| (edge, name.to_owned())).into(),
            Of {
                now: now.edge,
                usual: usual.edge,
                set: |this, edge, cx| this.choose_outline(cx, |choices| choices.edge = edge),
            },
            cx,
        );
        let areas = self.seg_row(
            ("areaCorners", "Corners of areas and lines"),
            &AREA_CORNERS,
            Of {
                now: now.areas,
                usual: usual.areas,
                set: |this, areas, cx| this.choose_outline(cx, |choices| choices.areas = areas),
            },
            cx,
        );
        let filled = self.switch_row(
            "Fill new shapes",
            Of {
                now: now.filled,
                usual: usual.filled,
                set: |this, filled, cx| this.choose_outline(cx, |choices| choices.filled = filled),
            },
            cx,
        );
        let drill = self.list_row(
            ("holeSize", "Mounting hole for"),
            MountingHole::COMMON
                .map(|(name, drill)| (drill, name.to_owned()))
                .into(),
            Of {
                now: now.hole_drill,
                usual: usual.hole_drill,
                set: |this, drill, cx| this.choose_outline(cx, |choices| choices.hole_drill = drill),
            },
            cx,
        );
        let kind = self.list_row::<HoleKind>(
            ("holeKind", "Mounting hole type"),
            HOLE_KINDS.map(|(kind, name)| (kind, name.to_owned())).into(),
            Of {
                now: now.hole_kind,
                usual: usual.hole_kind,
                set: |this, kind, cx| this.choose_outline(cx, |choices| choices.hole_kind = kind),
            },
            cx,
        );
        vec![
            edge,
            areas.found_by("polygon zone"),
            filled,
            drill.found_by("screw drill"),
            kind,
        ]
    }
}

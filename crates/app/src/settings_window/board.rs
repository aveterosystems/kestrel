//! How boards show when they are opened, and what is drawn on them.

use ecad_edit::{HoleKind, MountingHole};
use ecad_model::to_mm;
use gpui::Context;

use super::{
    Group, Row,
    rows::{Of, sliding},
};
use crate::{
    drawings::{
        net_colours::NetColourMode,
        seeing::{Seeing, WEAKEST_FRONT},
        shows::OtherLayers,
    },
    figures,
    outlines::{AREA_CORNERS, EDGE_SHAPES, HOLE_KINDS, OutlineChoices},
    settings::Settings,
    widgets::slider,
    workspace::Workspace,
};

/// The same names as under the drawing.
const OTHERS: [(OtherLayers, &str); 5] = {
    let [a, b, c, d, e] = OtherLayers::ALL;
    [(a.0, a.1), (b.0, b.1), (c.0, c.1), (d.0, d.1), (e.0, e.1)]
};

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
        let (settings, inks) = (&self.settings, self.inks());
        let seeing = &settings.seeing;
        let layers = figures::layers(&inks, settings.other_layers, settings.dimmed, seeing.front_now());
        let exact = exact
            .about(
                "Off draws pads with square corners and thin silkscreen. The files for the board maker are the same.",
            )
            .found_by("rounded square pad corners silkscreen width");
        let colours = colours.found_by("ratsnest");
        let mut groups = vec![
            Group::new("Layers", self.layers_at_first(cx)).drawn(layers),
            Group::new("Pads and silkscreen", vec![exact]).drawn(figures::pads(&inks, settings.exact_shapes)),
            Group::new("Net colours", vec![colours]).drawn(figures::net_colours(&inks, settings.net_colours)),
        ];
        groups.extend(self.net_settings(cx));
        groups.push(
            Group::new("Copper areas", vec![refill.found_by("zone pour")])
                .drawn(figures::areas(&inks, settings.refill)),
        );
        groups.extend(self.outline_settings(cx));
        groups
    }

    /// What holds for the board that is open as well, so that it can be seen.
    fn layers_at_first(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let (settings, usual) = (&self.settings, Settings::default());
        let others = self.seg_row(
            ("otherLayers", "Layers"),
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
        let mut rows = vec![
            others
                .about("Every board opens like this. The layer bar changes it for now.")
                .found_by("other hide show"),
            dimmed.found_by("opacity contrast"),
        ];
        rows.extend(self.front_settings(cx));
        rows
    }

    /// Whether the layer in front lets the others show through.
    fn front_settings(&self, cx: &mut Context<Self>) -> [Row; 2] {
        let (now, usual) = (self.settings.seeing, Seeing::default());
        let through = self.switch_row(
            "See through the current layer",
            Of {
                now: now.through,
                usual: usual.through,
                set: |this, through, cx| this.see(cx, |seeing| seeing.through = through),
            },
            cx,
        );
        let front = slider(
            "front",
            "Strength of the current layer",
            (now.front - WEAKEST_FRONT) / (1. - WEAKEST_FRONT),
            false,
            &self.theme,
            cx,
            |this, v, _, cx| this.see(cx, |seeing| seeing.front = WEAKEST_FRONT + v * (1. - WEAKEST_FRONT)),
        );
        let front = Row::new("Strength of the current layer", sliding(front))
            .about("Counts while it's seen through.")
            .reset(
                now.front != usual.front,
                cx.listener(move |this, _, _, cx| this.see(cx, |seeing| seeing.front = usual.front)),
            );
        [through.found_by("transparent translucent"), front.found_by("opacity")]
    }

    fn outline_settings(&self, cx: &mut Context<Self>) -> [Group; 3] {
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
        let inks = self.inks();
        let size = to_mm(now.hole_drill);
        [
            Group::new("Board outline", vec![edge]).drawn(figures::board_outline(&inks, now.edge)),
            Group::new("New areas and shapes", vec![areas.found_by("polygon zone"), filled])
                .drawn(figures::new_shapes(&inks, now.areas, now.filled)),
            Group::new("Mounting holes", vec![drill.found_by("screw drill"), kind]).drawn(figures::mounting_hole(
                &inks,
                now.hole_drill,
                now.hole_kind,
                format!("{size} mm"),
            )),
        ]
    }
}

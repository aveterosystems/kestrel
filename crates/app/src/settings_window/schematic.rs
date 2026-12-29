//! How schematics are drawn, and how wires are.

use gpui::Context;

use super::{Group, Row, rows::Of};
use crate::{
    drawings::schematic::{STYLES, Signs},
    figures,
    outlines::AREA_CORNERS,
    settings::Settings,
    sheet_tools::LENGTHS,
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn schematic_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let (settings, usual) = (&self.settings, Settings::default());
        let symbols = self.seg_row(
            ("symbols", "Symbols"),
            &STYLES,
            Of {
                now: settings.symbol_style,
                usual: usual.symbol_style,
                set: Self::set_symbol_style,
            },
            cx,
        );
        let symbols = symbols
            .about("Changes how resistors, capacitors and breakers are drawn. Your files aren't changed.")
            .found_by("IEC ANSI American style");
        let letters = self.switch_row(
            "KiCad's lettering",
            Of {
                now: settings.kicad_letters,
                usual: usual.kicad_letters,
                set: |this, _, cx| this.switch_lettering(cx),
            },
            cx,
        );
        let corners = self.seg_row(
            ("wireCorners", "Corners"),
            &AREA_CORNERS,
            Of {
                now: settings.wire_corners,
                usual: usual.wire_corners,
                set: Self::set_wire_corners,
            },
            cx,
        );
        let lengths = LENGTHS.map(|length| (length, self.gap_name(length)));
        let gap = self.list_row(
            ("wireGap", "Gap of Break wire"),
            lengths.into(),
            Of {
                now: settings.wire_gap,
                usual: usual.wire_gap,
                set: Self::set_wire_gap,
            },
            cx,
        );
        let (inks, signs) = (self.inks(), &settings.signs);
        vec![
            Group::new("Symbols", vec![symbols]).drawn(figures::symbols(&inks, settings.symbol_style)),
            Group::new("Lettering", vec![letters.found_by("font stroke text")])
                .drawn(figures::lettering(&inks, settings.kicad_letters)),
            Group::new("Nets", self.sign_settings(cx)).drawn(figures::net_signs(&inks, signs.power, signs.elsewhere)),
            Group::new("Wires and buses", vec![corners.found_by("bend angle")])
                .drawn(figures::wires(&inks, settings.wire_corners)),
            Group::new("Break wire", vec![gap]).drawn(figures::wire_gap(
                &inks,
                settings.wire_gap,
                self.gap_name(settings.wire_gap),
            )),
        ]
    }

    /// What the sheets show of their nets.
    fn sign_settings(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let (now, usual) = (self.settings.signs, Signs::default());
        let power = Of {
            now: now.power,
            usual: usual.power,
            set: |this: &mut Self, on, cx: &mut Context<Self>| this.sign(cx, |signs| signs.power = on),
        };
        let elsewhere = Of {
            now: now.elsewhere,
            usual: usual.elsewhere,
            set: |this: &mut Self, on, cx: &mut Context<Self>| this.sign(cx, |signs| signs.elsewhere = on),
        };
        let pairs = Of {
            now: now.pairs,
            usual: usual.pairs,
            set: |this: &mut Self, on, cx: &mut Context<Self>| this.sign(cx, |signs| signs.pairs = on),
        };
        let traces = Of {
            now: now.traces_nets,
            usual: usual.traces_nets,
            set: |this: &mut Self, on, cx: &mut Context<Self>| this.sign(cx, |signs| signs.traces_nets = on),
        };
        vec![
            self.switch_row("Colour power and ground", power, cx)
                .found_by("supply rail VCC GND"),
            self.switch_row("Show where labels go on", elsewhere, cx)
                .found_by("cross reference sheet"),
            self.switch_row("Show the rules of differential pairs", pairs, cx)
                .found_by("class width gap directive"),
            self.switch_row("Highlight the whole net under the pointer", traces, cx)
                .found_by("hover trace"),
        ]
    }
}

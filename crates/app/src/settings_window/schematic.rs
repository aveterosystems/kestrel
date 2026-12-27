//! How schematics are drawn, and how wires are.

use gpui::Context;

use super::{Group, rows::Of};
use crate::{
    drawings::schematic::STYLES, outlines::AREA_CORNERS, settings::Settings, sheet_tools::LENGTHS, workspace::Workspace,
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
        vec![
            Group::new("Drawing", vec![symbols, letters.found_by("font stroke text")]),
            Group::new("Wires and buses", vec![corners.found_by("bend angle"), gap]),
        ]
    }
}

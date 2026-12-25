//! The strip under the schematic: a tab for each sheet, in the order of the hierarchy, so any sheet is one click away.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Window, prelude::*};

use crate::{
    drawings::strips::{StripTab, strip_tab, tab_width},
    layout::Rect,
    overlays::MenuLine,
    widgets::tip,
    workspace::Workspace,
};

/// The room taken by the padding at the ends of the strip.
const ENDS: f32 = 16.;

impl Workspace {
    /// The strip in `rect`.
    pub(super) fn sheet_strip(&self, rect: Rect, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let tabs = self.design.facts.sheet_list.iter().map(|line| {
            let (at, name) = (line.at, self.design.sheet_name(line.at).to_owned());
            let width = tab_width(&name, false, window);
            let parts = match line.parts {
                1 => "1 part".to_owned(),
                n => format!("{n} parts"),
            };
            let tab = strip_tab(("sheet", at), name, None, at == self.sheet, true, theme)
                .tooltip(tip(theme, parts, String::new()))
                .on_click(cx.listener(move |this, _, _, cx| this.set_sheet(at, cx)));
            StripTab { tab, width }
        });
        let in_use = self.design.facts.sheet_list.iter().position(|l| l.at == self.sheet);
        let row = self.tab_row(
            "moresheets",
            tabs.collect(),
            (rect.w - ENDS, in_use),
            (sheet_line, None),
            cx,
        );
        self.strip("sheetstrip", "Sheets", rect).child(row).into_any_element()
    }
}

/// The line in the menu of a sheet whose tab does not fit.
fn sheet_line(this: &Workspace, k: usize) -> MenuLine {
    let at = this.design.facts.sheet_list.get(k).map_or(0, |l| l.at);
    MenuLine::new(this.design.sheet_name(at).to_owned(), move |this, _, cx| {
        this.set_sheet(at, cx)
    })
    .on(at == this.sheet)
}

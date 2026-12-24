//! Something on a sheet that is neither a part nor a net, such as a child sheet or a bus.

use gpui::{AnyElement, Context, Window, prelude::*};

use crate::{
    panels::{properties::SOME, section::list_line},
    widgets::button,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// Something that is only on the schematic: a child sheet, a bus, or a symbol that is no part of the board.
    pub(super) fn drawn_properties(
        &mut self,
        it: (u32, ecad_nets::Item),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (name, about, opens, nets) = self.sheet_thing_about(it);
        let open = opens.map(|i| {
            button("enter", "Open sheet", &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.show_sheet(i, cx)))
        });
        let mut out = vec![self.heading(name, about, open.into_iter().collect())];
        if !nets.is_empty() {
            let row = self.row_height();
            let rows = nets.iter().take(SOME).map(|&n| {
                list_line(
                    ("carries", n.0 as usize),
                    self.design.net_marked(n),
                    "",
                    false,
                    row,
                    &self.theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Net(n), false, cx)))
            });
            let mut rows = vec![Self::wide_rows(rows.collect())];
            rows.extend(self.cut_short_note(nets.len()));
            out.push(self.section("Carries", nets.len().to_string(), rows, window, cx));
        }
        out
    }
}

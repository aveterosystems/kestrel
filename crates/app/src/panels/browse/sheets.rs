//! The list of sheets, as a tree under each other, with the number of parts on each.

use gpui::{Context, Div, Stateful, Styled, prelude::*, px};

use crate::{design::facts::SheetLine, panels::section::list_line, workspace::Workspace};

impl Workspace {
    pub(super) fn sheet_rows(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let theme = &self.theme;
        let design = &self.design;
        design
            .facts
            .sheet_list
            .iter()
            .map(|&SheetLine { at: i, deep, parts }| {
                let n = if parts > 0 { parts.to_string() } else { String::new() };
                let on = i == self.sheet;
                list_line(
                    ("sheet", i),
                    design.sheet_name(i).to_owned(),
                    n,
                    on,
                    self.row_height(),
                    theme,
                )
                .pl(px(12. + 12. * deep.min(8) as f32))
                .when(on, |s| s.bg(theme.pick))
                .on_click(cx.listener(move |this, _, _, cx| this.show_sheet(i, cx)))
            })
            .collect()
    }
}

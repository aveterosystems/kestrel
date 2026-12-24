//! The sheet on show, when nothing on it is selected.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

use crate::{
    panels::{properties::SOME, section::list_line},
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn sheet_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let count = design.schematic.instances.len();
        if count == 0 {
            return vec![self.heading("No schematic", "This design has only a board.", vec![])];
        }
        let mut out = vec![self.heading(
            design.sheet_name(self.sheet).to_owned(),
            format!("Sheet {} of {count}", self.sheet + 1),
            vec![],
        )];
        let on = |i: &&usize| {
            let on = design.facts.symbols.get(design.board.footprints[**i].reference());
            on.is_some_and(|l| l.iter().any(|s| s.0 == self.sheet))
        };
        let parts: Vec<usize> = design.facts.part_list.iter().filter(on).copied().collect();
        let body = if parts.is_empty() {
            vec![
                div()
                    .text_color(theme.ink2)
                    .child("Only sheets here.")
                    .into_any_element(),
            ]
        } else {
            self.part_rows(&parts, cx)
        };
        out.push(self.section("Parts", parts.len().to_string(), body, window, cx));
        let say = div()
            .text_color(theme.ink2)
            .child("No checks have been run.")
            .into_any_element();
        out.push(self.section("Checks", "", vec![say], window, cx));
        out
    }

    fn part_rows(&self, parts: &[usize], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let design = &self.design;
        let rows = parts.iter().take(SOME).map(|&i| {
            let f = &design.board.footprints[i];
            let (name, value) = (f.reference().to_owned(), f.value().to_owned());
            list_line(("part", i), name, value, false, self.row_height(), &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Parts(vec![i]), false, cx)))
        });
        let mut out = vec![Self::wide_rows(rows.collect())];
        out.extend(self.cut_short_note(parts.len()));
        out
    }
}

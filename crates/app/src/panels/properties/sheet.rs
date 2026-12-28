//! The sheet on show, when nothing on it is selected.

use std::sync::Arc;

use ecad_nets::{Item, Page, property};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

use crate::{
    checks::Set,
    design::names::by_name,
    panels::{properties::SOME, section::list_line},
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn sheet_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let (design, sheet) = (self.drawn_design().clone(), self.drawn_sheet());
        let count = design.schematic.instances.len();
        if count == 0 {
            return vec![self.heading("No schematic", "No schematic in this design.", vec![])];
        }
        let mut out = vec![self.heading(
            design.sheet_name(sheet).to_owned(),
            format!("Sheet {} of {count}", sheet + 1),
            vec![],
        )];
        out.push(self.checks_line(Set::Schematic, cx));
        let parts = self.parts_here();
        let body = if parts.is_empty() {
            vec![
                div()
                    .text_color(theme.ink2)
                    .child("No parts on this sheet.")
                    .into_any_element(),
            ]
        } else {
            self.part_rows(&parts, cx)
        };
        out.push(self.section("Parts", parts.len().to_string(), body, window, cx));
        out.extend(self.page_sections(window, cx));
        out
    }

    /// The parts on this sheet by name, each with its symbol there. A new part is not on the board yet, so the board
    /// cannot tell.
    fn parts_here(&self) -> Vec<(Arc<str>, u32)> {
        let shown = self.drawn_sheet();
        let on = |(name, uses): (&Arc<str>, &Vec<(usize, u32)>)| {
            let here = uses.iter().find(|(sheet, _)| *sheet == shown)?;
            Some((name.clone(), here.1))
        };
        let mut parts: Vec<_> = self.drawn_design().facts.symbols.iter().filter_map(on).collect();
        parts.sort_by(|a, b| by_name(&a.0, &b.0));
        parts
    }

    fn part_rows(&self, parts: &[(Arc<str>, u32)], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (design, sheet) = (self.drawn_design(), self.drawn_sheet());
        // Nothing is selected in what isn't the user's own.
        let is_own = self.watched().is_none();
        let page = Page::new(&design.schematic, sheet);
        let rows = parts.iter().take(SOME).map(|(name, symbol)| {
            let symbol = *symbol;
            let part = design.facts.part_of.get(name).copied();
            let value = page.as_ref().and_then(|page| {
                let symbol = page.sheet().symbols.get(symbol as usize)?;
                property(&symbol.properties, "Value").map(str::to_owned)
            });
            list_line(
                ("part", symbol as usize),
                name.to_string(),
                value.unwrap_or_default(),
                false,
                self.row_height(),
                &self.theme,
            )
            .when(is_own, |line| {
                line.on_click(cx.listener(move |this, _, _, cx| {
                    let on_sheet = || Selection::Drawn(vec![(sheet as u32, Item::Symbol(symbol))]);
                    let selection = part.map_or_else(on_sheet, |part| Selection::Parts(vec![part]));
                    this.select(selection, false, cx)
                }))
            })
        });
        let mut out = vec![Self::wide_rows(rows.collect())];
        out.extend(self.cut_short_note(parts.len()));
        out
    }
}

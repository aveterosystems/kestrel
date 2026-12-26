//! The list that a symbol's footprint is chosen from, under its row in the properties panel.

use gpui::{Context, Div, Styled, Window, prelude::*, px};

use super::{choices::Choice, details::footprint_lines};
use crate::{widgets::field, workspace::Workspace};

impl Workspace {
    pub(crate) fn footprints_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.find_suited(cx);
        let picking = &self.parts.picking;
        let ids = picking.listed();
        let lines = footprint_lines(&ids, None);
        let rows = ids.iter().zip(lines).enumerate().map(|(n, (id, line))| Choice {
            name: if id.is_empty() {
                "No footprint".into()
            } else {
                line.name
            },
            is_on: n == picking.at,
            ..line
        });
        let rows = rows.collect();
        let why_empty = match (&self.parts.search, &picking.suited) {
            (None, _) | (_, None) => "Reading your libraries…",
            _ if self.inputs.part_footprint.read(cx).value().trim().is_empty() => "Type to search all footprints.",
            _ => "No footprint has these words.",
        };
        let top = field(&self.inputs.part_footprint, &self.theme, window, cx).mb(px(6.));
        self.choice_list(rows, Some(top), why_empty, cx, |this, n, window, cx| {
            this.take_footprint(n, window, cx);
        })
        .debug_selector(|| "footprints".into())
    }
}

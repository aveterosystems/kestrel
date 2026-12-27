//! The lines that are in doubt: the button that lists only those, and the note for a design without part numbers.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Toggled, Window, div, prelude::*, px};

use crate::{
    widgets::{quiet, tip},
    workspace::Workspace,
};

impl Workspace {
    /// How many lines are in doubt. A click lists only those, each with what is in doubt about it.
    pub(crate) fn doubts_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.bom.review.doubts.len();
        let on = self.bom.only_doubts;
        let about = if on {
            "Show all lines"
        } else {
            "Only lines with warnings"
        };
        let button = quiet("doubts", format!("{count} to check"), on, &self.theme)
            .debug_selector(|| "doubts".into())
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .tooltip(tip(&self.theme, about, String::new()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.bom.only_doubts = !this.bom.only_doubts;
                this.datasheets.missing.is_only = false;
                cx.notify();
            }));
        (count > 0).then(|| button.flex_none().into_any_element())
    }

    /// Opens the table with only the lines in doubt.
    pub(crate) fn list_doubts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // While a board is built, only what is to be placed is listed.
        self.stop_building(cx);
        self.list_parts();
        self.bom.only_doubts = true;
        self.datasheets.missing.is_only = false;
        if self.bom.review.doubts.is_empty() {
            self.flash("No warnings in the bill of materials.", cx);
        }
        self.run("bom", window, cx);
    }

    /// The table, under one line when no part has a part number. Then it is not said of every line.
    pub(crate) fn with_note(&self, table: AnyElement) -> AnyElement {
        let words = "No part has a part number, so missing ones aren't flagged.";
        let note = div()
            .flex_none()
            .px(px(18.))
            .py(px(5.))
            .truncate()
            .text_color(self.theme.ink2);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(self.bom.review.has_no_numbers.then(|| note.child(words)))
            .child(table)
            .into_any_element()
    }
}

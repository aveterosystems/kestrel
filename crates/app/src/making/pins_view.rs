//! What is asked of a symbol: its name and a table of its pins.

use gpui::{AnyElement, Context, IntoElement, Window};

use super::{
    boxes::Asked,
    pins_form::{Detail, NEW_NAME},
};
use crate::{widgets::heading, workspace::Workspace};

/// How many lines of the table are in sight.
const LINES: usize = 16;

impl Workspace {
    pub(super) fn pin_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut row = |asked: &[(Detail, &'static str, &'static str)]| {
            let boxes = asked.iter().map(|(detail, name, empty)| {
                let body = self.making_box(Asked::Part(*detail), name, *empty, window, cx);
                (*name, body)
            });
            let boxes = boxes.collect();
            crate::library_editor::labelled_boxes(boxes, None, &self.theme).into_any_element()
        };
        let mut out = vec![
            row(&[(Detail::Name, "Name", NEW_NAME), (Detail::Reference, "Reference", "U")]),
            row(&[(Detail::Description, "Description", "None")]),
            row(&[(Detail::Datasheet, "Datasheet", "None")]),
            heading("Pins").into_any_element(),
            self.making_hint("Paste a table from a datasheet or spreadsheet, one pin on each line."),
        ];
        out.push(self.making_table(LINES, window, cx).into_any_element());
        out.push(
            self.making_hint(
                "Columns: number, name, type. Group, unit and side are optional and need a line of titles.",
            ),
        );
        out
    }
}

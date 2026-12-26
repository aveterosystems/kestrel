//! The boxes to tick in the table, and how much is done.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{widgets::tick_box, workspace::Workspace};

impl Workspace {
    /// The box of one line of the table, and whether the line is done. `None` when no board is built.
    pub(crate) fn line_box(&self, line: usize, cx: &mut Context<Self>) -> Option<(AnyElement, bool)> {
        self.assembly.as_ref()?;
        let parts = &self.bom.list.lines.get(line)?.parts;
        let left = self.placed().left(&self.design.board, parts).len();
        let on = match left {
            0 => Some(true),
            _ if left == parts.len() => Some(false),
            _ => None,
        };
        let name = if left == 0 {
            "Mark as not placed"
        } else {
            "Mark this line as placed"
        };
        let button = tick_box(("placed", line), name, on, &self.theme)
            .debug_selector(|| format!("placed {line}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                // The row under the box would select the line.
                cx.stop_propagation();
                if let Some(line) = this.bom.list.lines.get(line) {
                    let parts = line.parts.clone();
                    this.tick_parts(&parts, cx);
                }
            }));
        Some((button.into_any_element(), left == 0))
    }

    /// How much is done, such as "34 of 128 placed". `None` when no board is built.
    pub(crate) fn progress_in_words(&self) -> Option<String> {
        self.assembly.as_ref()?;
        let (done, all) = self.placed().count(&self.design.board, &self.bom.list);
        Some(format!("{done} of {all} placed"))
    }

    /// The same over the table.
    pub(crate) fn progress_note(&self) -> Option<AnyElement> {
        let words = self.progress_in_words()?;
        let note = div().flex_none().px(px(9.)).text_color(self.theme.ink2);
        Some(note.child(words).into_any_element())
    }
}

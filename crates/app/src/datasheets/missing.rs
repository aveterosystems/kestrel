//! The lines of the parts list whose parts have no datasheet on this computer: how many there are, and listing only
//! those.

use std::{collections::BTreeSet, sync::Arc};

use gpui::{AnyElement, Context, IntoElement, Toggled, Window, prelude::*};

use crate::{
    assistant::documents::wants_datasheet,
    widgets::{quiet, tip},
    workspace::Workspace,
};

#[derive(Default)]
pub(crate) struct Missing {
    /// The lines by their place in the list.
    pub lines: Arc<BTreeSet<usize>>,
    /// Only those are listed.
    pub is_only: bool,
    /// Which list they are of, whether the libraries were read, and which state of the shelf.
    stamp: Option<(u32, bool, u64)>,
}

impl Missing {
    /// What the table lists, if it is only those.
    pub(crate) fn only(&self) -> Option<&Arc<BTreeSet<usize>>> {
        // Nobody is left with an empty table once the last one is there.
        (self.is_only && !self.lines.is_empty()).then_some(&self.lines)
    }
}

impl Workspace {
    /// Looks again which lines have none, if the list or the shelf has changed since.
    pub(crate) fn find_missing_datasheets(&mut self) {
        let stamp = (
            self.bom.made,
            self.parts.index().is_some(),
            self.assistant.documents.changes(),
        );
        if self.datasheets.missing.stamp == Some(stamp) {
            return;
        }
        // shortcut: each chip has a small file read here, 0.1 ms at most, remember them when a board has thousands
        let is_missing = |reference: &String| {
            let asked = self.datasheet_of(reference);
            asked.is_some_and(|asked| wants_datasheet(reference, &asked) && !self.assistant.documents.has(&asked.of))
        };
        let lines = self.bom.list.lines.iter().enumerate();
        let lines = lines.filter(|(_, line)| line.references.iter().any(is_missing));
        self.datasheets.missing.lines = Arc::new(lines.map(|(at, _)| at).collect());
        self.datasheets.missing.stamp = Some(stamp);
    }

    /// How many lines have none. A click lists only those.
    pub(crate) fn missing_datasheets_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let missing = &self.datasheets.missing;
        let (count, on) = (missing.lines.len(), missing.is_only);
        let about = match on {
            true => "Show all lines",
            false => "Only parts without a datasheet",
        };
        let name = format!("{count} without datasheet");
        let button = quiet("nodatasheets", name, on, &self.theme)
            .debug_selector(|| "no datasheets".into())
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .tooltip(tip(&self.theme, about, String::new()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.datasheets.missing.is_only = !this.datasheets.missing.is_only;
                this.bom.only_doubts = false;
                cx.notify();
            }));
        (count > 0).then(|| button.flex_none().into_any_element())
    }

    /// Opens the parts list with only those.
    pub(crate) fn list_missing_datasheets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_building(cx);
        self.list_parts();
        self.find_missing_datasheets();
        self.datasheets.missing.is_only = true;
        self.bom.only_doubts = false;
        if self.datasheets.missing.lines.is_empty() {
            self.flash("Every part that needs a datasheet has one.", cx);
        }
        self.run("bom", window, cx);
    }
}

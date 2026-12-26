//! The reference and value of a part on the board, to type, as when parts are numbered anew on the board.

use std::sync::Arc;

use ecad_edit::{Command, Setting};
use ecad_model::Footprint;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{editing::typed::new_box, widgets::rows::named, workspace::Workspace};

/// The keys of the two boxes, which are also their names.
const NAMES: [&str; 2] = ["Reference", "Value"];

impl Workspace {
    /// A row for each, and which footprint it has.
    pub(super) fn part_naming(
        &mut self,
        part: usize,
        footprint: &Arc<Footprint>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = vec![];
        for key in NAMES {
            let body = self.naming_box(part, key, window, cx);
            rows.push(named(&self.theme, key, body).into_any_element());
        }
        rows.push(self.own_footprint_row(footprint));
        self.section("Part", "", rows, window, cx)
    }

    fn naming_box(&mut self, part: usize, key: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let footprint = self.design.board.footprints.get(part);
        let shown = footprint.map_or("", |f| if key == "Value" { f.value() } else { f.reference() });
        let about = (self.editing.revision, self.selection.clone());
        // The box is made once and kept, so it acts on what it was last filled for, never on the part it began with.
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.naming_entered(key, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(key.into(), entered, window, cx);
        let theme = self.theme.clone();
        let body = self
            .editing
            .words
            .show_in_row(&key, (shown.to_owned(), "", about), make, &theme, window, cx);
        let wrong = self.editing.words.wrong(&key).map(str::to_owned);
        div()
            .debug_selector(move || format!("box {key}"))
            .child(body)
            .children(wrong.map(|why| div().px(px(7.)).my(px(4.)).text_color(theme.err).child(why)))
    }

    fn naming_entered(&mut self, key: &'static str, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.editing.words.typed(&key, cx) else {
            return;
        };
        let holds = about.0 == self.editing.revision && self.editing.carried.is_none();
        if words == shown.trim() || !holds {
            return self.editing.words.fill(&key, shown, about, window, cx);
        }
        if words.is_empty() && key == "Reference" {
            return self.editing.words.refuse(&key, "A part needs a reference.".into());
        }
        let to = if key == "Value" {
            Setting::Value(words.as_str().into())
        } else {
            Setting::Reference(words.as_str().into())
        };
        let command = Command::Set {
            items: about.1.things(),
            to,
        };
        match command.on(&self.design.board) {
            Ok(_) => {
                self.edit(&command, cx);
                let about = (self.editing.revision, self.selection.clone());
                self.editing.words.fill(&key, words, about, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} It stays as it was."), cx);
                self.editing.words.fill(&key, shown, about, window, cx);
            }
            Err(why) => self.editing.words.refuse(&key, why.to_string()),
        }
        cx.notify();
    }
}

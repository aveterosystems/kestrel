//! The reference and value of a part on the board, to type, as when parts are numbered anew on the board.

use std::sync::Arc;

use ecad_edit::{Command, Setting};
use ecad_model::Footprint;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Window, div, prelude::*};

use crate::{
    drafting::Word,
    editing::typed::new_box,
    widgets::{refusal, rows::named},
    workspace::Workspace,
};

/// The keys of the two boxes, which are also their names.
const NAMES: [&str; 2] = ["Reference", "Value"];

impl Workspace {
    /// A row for each, and which footprint it has.
    pub(super) fn part_naming(
        &mut self,
        footprint: &Arc<Footprint>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = vec![];
        for key in NAMES {
            let shown = if key == "Value" {
                footprint.value()
            } else {
                footprint.reference()
            };
            rows.push(self.naming_row(key, shown.to_owned(), window, cx));
        }
        rows.push(self.own_footprint_row(footprint, 1));
        self.section("Part", "", rows, window, cx)
    }

    /// The box for one of them, of one part or of several.
    pub(super) fn naming_row(
        &mut self,
        key: &'static str,
        shown: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
            .show_in_row(&key, (shown, ("", ""), about), make, &theme, window, cx);
        if self.is_opened_now(&Word::Field(key.into())) {
            self.editing.words.focus(&key, window, cx);
        }
        let refusal = refusal(self.editing.words.wrong(&key), &theme);
        let body = div()
            .debug_selector(move || format!("box {key}"))
            .child(body)
            .children(refusal);
        named(&theme, key, body).into_any_element()
    }

    fn naming_entered(&mut self, key: &'static str, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.editing.words.typed(&key, cx) else {
            return;
        };
        let holds = about.0 == self.editing.revision && self.editing.carried.is_none();
        if leaving {
            // Where several differ, the list of what they say takes its place again.
            self.shut_field(key, cx);
        }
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
                self.flash(format!("{why} Nothing was changed."), cx);
                self.editing.words.fill(&key, shown, about, window, cx);
            }
            Err(why) => self.editing.words.refuse(&key, why.to_string()),
        }
        cx.notify();
    }
}

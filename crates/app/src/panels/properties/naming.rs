//! The reference and value of a part on the board, to type, as when parts are numbered anew on the board.

use ecad_edit::{Command, Setting};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{editing::typed::new_box, workspace::Workspace};

/// The keys of the two boxes, which are also their names.
const NAMES: [&str; 2] = ["Reference", "Value"];

impl Workspace {
    /// Both boxes, side by side, for one part of the board.
    pub(super) fn part_naming(&mut self, part: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let boxes: Vec<Div> = NAMES
            .iter()
            .map(|&key| self.naming_box(part, key, window, cx))
            .collect();
        let theme = self.theme.clone();
        let wrong = NAMES
            .iter()
            .find_map(|key| self.editing.words.wrong(key).map(str::to_owned));
        let named = NAMES.iter().zip(boxes).map(|(name, body)| {
            let label = div().text_size(px(12.)).text_color(theme.ink3).mb(px(1.)).child(*name);
            div().flex_1().min_w_0().child(label).child(body)
        });
        let body = div()
            .child(div().flex().gap(px(6.)).children(named))
            .children(wrong.map(|why| div().mt(px(4.)).text_color(theme.err).child(why)));
        self.section("Name", String::new(), vec![body.into_any_element()], window, cx)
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
            .show(&key, (shown.to_owned(), "", about), make, &theme, window, cx);
        div().debug_selector(move || format!("box {key}")).child(body)
    }

    fn naming_entered(&mut self, key: &'static str, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.editing.words.typed(&key, cx) else {
            return;
        };
        let holds = about.0 == self.editing.revision && self.editing.carried.is_none();
        if words == shown.trim() || !holds {
            return self.editing.words.fill(&key, shown, about, window, cx);
        }
        if words.trim().is_empty() && key == "Reference" {
            return self.editing.words.refuse(&key, "A part needs a reference.".into());
        }
        let words = words.trim().into();
        let to = if key == "Value" {
            Setting::Value(words)
        } else {
            Setting::Reference(words)
        };
        let command = Command::Set {
            items: about.1.things(),
            to,
        };
        match command.on(&self.design.board) {
            Ok(_) => {
                self.edit(&command, cx);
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

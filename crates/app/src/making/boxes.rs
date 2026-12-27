//! The boxes to type in. Each letter counts at once, so that the drawing beside them follows.

use gpui::{AppContext, Context, Div, Role, SharedString, Window, div, prelude::*};
use gpui_base::input::{InputAccessibility, InputEvent, InputState, TextareaState};

use super::{Making, examples, package_form::Field, pins_form::Detail};
use crate::{
    library_editor::labelled_boxes,
    widgets::{field, text_area},
    workspace::Workspace,
};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Asked {
    /// Of a package of this kind.
    Package(usize, Field),
    Part(Detail),
}

impl Workspace {
    /// Boxes side by side, each under its name.
    pub(super) fn making_row(
        &mut self,
        asked: impl IntoIterator<Item = (Asked, &'static str)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let boxes = asked
            .into_iter()
            .map(|(asked, name)| {
                let empty = match asked {
                    Asked::Package(_, field) => examples::when_empty(field),
                    Asked::Part(_) => "",
                };
                (name, self.making_box(asked, name, empty, window, cx))
            })
            .collect();
        labelled_boxes(boxes, None, &self.theme)
    }

    /// A box, made when it is first shown.
    pub(super) fn making_box(
        &mut self,
        asked: Asked,
        name: &'static str,
        empty: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let empty = empty.into();
        if !self.making.boxes.contains_key(&asked) {
            let words = self.making.words(asked).to_owned();
            let state = cx.new(|cx| {
                let mut state = InputState::new(window, cx);
                state.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some(name.into())));
                state.set_value(words, window, cx);
                state
            });
            cx.subscribe(&state, move |this, state, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    let words = state.read(cx).value().to_string();
                    this.answer(asked, words, cx);
                }
            })
            .detach();
            self.making.boxes.insert(asked, (state, SharedString::default()));
        }
        let Some((state, shown)) = self.making.boxes.get_mut(&asked) else {
            return div();
        };
        if *shown != empty {
            shown.clone_from(&empty);
            state.update(cx, |state, cx| state.set_placeholder(empty, window, cx));
        }
        field(state, &self.theme, window, cx).debug_selector(move || format!("{asked:?}"))
    }

    /// The box for a table, which takes many lines.
    pub(super) fn making_table(&mut self, high: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let what = self.making.what;
        if !self.making.tables.contains_key(&what) {
            let (name, words, empty) = self.making.table(what);
            let state = cx.new(|cx| {
                let mut state = TextareaState::new(window, cx)
                    .rows(high)
                    .soft_wrap(false)
                    .placeholder(empty);
                state.set_accessibility(
                    InputAccessibility::new(Some(Role::MultilineTextInput)).with_label(Some(name.into())),
                );
                state.set_value(words, window, cx);
                state
            });
            cx.subscribe(&state, move |this, state, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    let words = state.read(cx).value().to_string();
                    this.table_typed(what, words, cx);
                }
            })
            .detach();
            self.making.tables.insert(what, state);
        }
        text_area(&self.making.tables[&what], &self.theme, window, cx).debug_selector(|| "making table".into())
    }

    fn table_typed(&mut self, what: Making, words: String, cx: &mut Context<Self>) {
        match what {
            Making::Footprint => self.making.package.set(Field::Pads, words),
            Making::Symbol => self.making.part.pins = words,
        }
        self.make_again(cx);
    }

    fn answer(&mut self, asked: Asked, words: String, cx: &mut Context<Self>) {
        match asked {
            Asked::Package(_, field) => self.making.package.set(field, words),
            Asked::Part(detail) => self.making.part.set(detail, words),
        }
        self.make_again(cx);
    }
}

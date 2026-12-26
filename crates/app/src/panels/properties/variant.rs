//! The variant chosen in the properties: how one part differs in it, and, with nothing selected, its name and what it
//! is for.

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::typed::new_box,
    widgets::{button, rows::named, tick},
    workspace::Workspace,
};

/// The keys of the boxes, which are also their names.
const VALUE: &str = "Value in variant";
const NAME: &str = "Name";
const DESCRIPTION: &str = "Description";

impl Workspace {
    /// Whether the part is fitted in the variant chosen, and its value there. `None` when no variant is chosen.
    pub(super) fn part_variant(
        &mut self,
        part: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = self.in_variant(part)?;
        let name = self.design.variant()?.to_owned();
        let fitted = tick("variant fitted", "Fitted", now.fitted, &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.fit_in_variant(part, !now.fitted, cx)));
        let value = self.variant_box(VALUE, now.value.to_string(), window, cx);
        let rows = vec![
            fitted.into_any_element(),
            named(&self.theme, "Value", value).into_any_element(),
        ];
        Some(self.section("Variant", name, rows, window, cx))
    }

    /// The name and description of the variant chosen, and a way to take it away. Only with a board, which keeps
    /// the list.
    pub(super) fn variant_about(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let name = self.design.variant()?.to_owned();
        if !self.design.has_board {
            return None;
        }
        let list = &self.design.board.variants.list;
        let description = list
            .iter()
            .find(|v| *v.name == *name)
            .map_or("", |v| &v.description)
            .to_owned();
        let name_box = self.variant_box(NAME, name.clone(), window, cx);
        let description_box = self.variant_box(DESCRIPTION, description, window, cx);
        let gone = name.clone();
        let delete = button("delete variant", "Delete variant", &self.theme)
            .mt(px(6.))
            .on_click(cx.listener(move |this, _, _, cx| this.rename_variant(gone.as_str().into(), None, cx)));
        let rows = vec![
            named(&self.theme, "Name", name_box).into_any_element(),
            named(&self.theme, "Description", description_box).into_any_element(),
            div().flex().child(delete).into_any_element(),
        ];
        Some(self.section("Variant", "", rows, window, cx))
    }

    fn variant_box(&mut self, key: &'static str, shown: String, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let about = (self.editing.revision, self.selection.clone());
        let entered = move |this: &mut Self, _, window: &mut Window, cx: &mut Context<Self>| {
            this.variant_entered(key, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(key.into(), entered, window, cx);
        let theme = self.theme.clone();
        let body = self
            .editing
            .words
            .show_in_row(&key, (shown, "None", about), make, &theme, window, cx);
        let wrong = self.editing.words.wrong(&key).map(str::to_owned);
        div()
            .flex_1()
            .min_w_0()
            .debug_selector(move || format!("box {key}"))
            .child(body)
            .children(wrong.map(|why| div().px(px(7.)).my(px(4.)).text_color(theme.err).child(why)))
    }

    fn variant_entered(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.editing.words.typed(&key, cx) else {
            return;
        };
        let words = words.trim().to_owned();
        let (Some(variant), true) = (
            self.design.variant().map(str::to_owned),
            about.0 == self.editing.revision,
        ) else {
            return self.editing.words.fill(&key, shown, about, window, cx);
        };
        if words == shown.trim() {
            return self.editing.words.fill(&key, shown, about, window, cx);
        }
        match key {
            NAME => match self.why_not_named(&variant, &words) {
                Some(why) => self.editing.words.refuse(&key, why.into()),
                None => self.rename_variant(variant.into(), Some(words.as_str().into()), cx),
            },
            DESCRIPTION => self.describe_variant(&variant, &words, cx),
            _ => {
                if let [part] = self.selected_parts()[..] {
                    self.value_in_variant(part, &words, cx);
                }
            }
        }
        if self.editing.words.wrong(&key).is_none() {
            let about = (self.editing.revision, self.selection.clone());
            self.editing.words.fill(&key, words, about, window, cx);
        }
        cx.notify();
    }
}

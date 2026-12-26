//! The texts on the board that are selected: what they say, how large and heavy their letters are, which side of them
//! stands at their place, and whether they are read from below. Also whether drawn circles, boxes and outlines are
//! filled.

use ecad_edit::{Command, Item, Setting, TextSetting};
use ecad_model::{Fill, HAlign, ShapeKind, Text};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::{boxes::Figure, typed::new_box},
    widgets::{Seg, chip, choice, mixed_tick, refusal, rows::named, seg},
    workspace::Workspace,
};

/// The key of the box for what texts say.
pub(crate) const WORDS: &str = "words";

const ALIGNS: [(HAlign, &str); 3] = [
    (HAlign::Left, "Left"),
    (HAlign::Centre, "Centre"),
    (HAlign::Right, "Right"),
];

impl Workspace {
    /// What can be changed about the texts of the board that are selected.
    pub(super) fn lettering_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let texts = self.selected_texts();
        if texts.is_empty() {
            return None;
        }
        let same = |of: fn(&Text) -> bool| {
            let mut all = texts.iter().map(|&(_, t)| of(t));
            let first = all.next();
            first.filter(|f| all.all(|v| v == *f))
        };
        let (bold, italic, mirrored) = (
            same(|t| t.style.bold),
            same(|t| t.style.italic),
            same(|t| t.style.mirrored),
        );
        let align = {
            let mut all = texts.iter().map(|(_, t)| t.style.h);
            let first = all.next();
            first.filter(|f| all.all(|v| v == *f))
        };
        let words = self.words_box(window, cx);
        let words = named(&self.theme, "Text", words).into_any_element();
        let sizes = [Figure::TextHeight, Figure::TextThickness].map(|figure| self.figure_row(figure, window, cx));
        let looks = div()
            .flex()
            .gap(px(5.))
            .pt(px(5.))
            .child(self.text_chip("bold", "Bold", bold, TextSetting::Bold, cx))
            .child(self.text_chip("italic", "Italic", italic, TextSetting::Italic, cx))
            .child(self.text_chip("mirrored", "Mirrored", mirrored, TextSetting::Mirrored, cx));
        let aligned = seg(
            "textalign",
            Seg::Wide,
            ALIGNS.iter().map(|(_, name)| choice(*name)).collect(),
            align.and_then(|a| ALIGNS.iter().position(|(one, _)| *one == a)),
            &self.theme,
            cx,
            |this, n, _, cx| this.set_texts(TextSetting::Align(ALIGNS[n].0), cx),
        );
        let ends = [
            looks.into_any_element(),
            div().mt(px(6.)).child(aligned.w_full()).into_any_element(),
        ];
        let body = [words].into_iter().chain(sizes).chain(ends).collect();
        Some(self.section("Text", "", body, window, cx))
    }

    /// A tick for drawn circles, boxes and outlines that are selected, to fill them or not.
    pub(super) fn fill_tick(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let board = &self.design.board;
        let fills: Vec<Fill> = (self.selection.things().into_iter())
            .filter_map(|item| match item {
                Item::Shape(n) => board.shapes.get(n as usize),
                _ => None,
            })
            .filter(|s| {
                matches!(
                    s.kind,
                    ShapeKind::Circle { .. } | ShapeKind::Rect { .. } | ShapeKind::Polygon(_)
                )
            })
            .map(|s| s.fill)
            .collect();
        let first = *fills.first()?;
        let on = fills.iter().all(|f| *f == first).then_some(first != Fill::None);
        let tick = mixed_tick("filled", "Filled", on, &self.theme).on_click(cx.listener(move |this, _, _, cx| {
            let to = Setting::Fill(if on == Some(true) { Fill::None } else { Fill::Solid });
            let items = this.selection.things();
            this.edit(&Command::Set { items, to }, cx);
        }));
        Some(div().mt(px(2.)).mb(px(6.)).child(tick).into_any_element())
    }

    fn selected_texts(&self) -> Vec<(Item, &Text)> {
        let board = &self.design.board;
        let texts = self.selection.things().into_iter().filter_map(|item| match item {
            Item::Text(n) => Some((item, board.texts.get(n as usize)?)),
            _ => None,
        });
        texts.collect()
    }

    fn text_chip(
        &self,
        id: &'static str,
        name: &'static str,
        on: Option<bool>,
        set: fn(bool) -> TextSetting,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        chip(id, name, on, &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.set_texts(set(on != Some(true)), cx)))
    }

    fn set_texts(&mut self, to: TextSetting, cx: &mut Context<Self>) {
        let items = self.selected_texts().into_iter().map(|(item, _)| item).collect();
        self.edit(
            &Command::Set {
                items,
                to: Setting::Text(to),
            },
            cx,
        );
    }

    /// The box for what the texts say, as written, so variables stay variables.
    fn words_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let texts = self.selected_texts();
        let first = texts.first().map(|(_, t)| t.text.to_string()).unwrap_or_default();
        let same = texts.iter().all(|(_, t)| *t.text == *first);
        let (shown, placeholder) = if same { (first, "") } else { (String::new(), "Mixed") };
        let about = (self.editing.revision, self.selection.clone());
        let entered = |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.words_entered(leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box("Text".into(), entered, window, cx);
        let theme = self.theme.clone();
        let boxes = &mut self.editing.words;
        let body = boxes.show_in_row(&WORDS, (shown, (placeholder, ""), about), make, &theme, window, cx);
        let refusal = refusal(boxes.wrong(&WORDS), &theme);
        div().debug_selector(|| "box text".into()).child(body).children(refusal)
    }

    fn words_entered(&mut self, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.editing.words.typed(&WORDS, cx) else {
            return;
        };
        let holds = about.0 == self.editing.revision && self.editing.carried.is_none();
        if words == shown.trim() || !holds {
            return self.editing.words.fill(&WORDS, shown, about, window, cx);
        }
        let to = Setting::Text(TextSetting::Words(words.as_str().into()));
        let command = Command::Set {
            items: about.1.things(),
            to,
        };
        match command.on(&self.design.board) {
            Ok(_) => {
                self.edit(&command, cx);
                let about = (self.editing.revision, self.selection.clone());
                self.editing.words.fill(&WORDS, words, about, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} The text stays as it was."), cx);
                self.editing.words.fill(&WORDS, shown, about, window, cx);
            }
            Err(why) => self.editing.words.refuse(&WORDS, why.to_string()),
        }
        cx.notify();
    }
}

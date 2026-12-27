//! What both windows share: what is asked at the left, the drawing at the right with what it was made by under it, and
//! the buttons.

use ecad_model::Severity;
use gpui::{AnyElement, Context, Div, ParentElement, Styled, Window, div, prelude::*, px};

use super::{Made, Making};
use crate::{
    checks::marks::severity_mark,
    overlays::{INSET, room_for_window},
    panels::section::scroller,
    parts::{Drawing, StageOf},
    widgets::{button, main_button},
    workspace::Workspace,
};

/// The size of a window, if there is room for it.
const WIDE: f32 = 980.;
const HIGH: f32 = 700.;
/// The width of what is asked.
const ASKED: f32 = 364.;
/// The height of the 3D model under the footprint.
const MODEL: f32 = 190.;

impl Workspace {
    pub(crate) fn making_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (wide, high) = room_for_window(window);
        let (wide, high) = (wide.min(WIDE), high.min(HIGH));
        let (title, asked) = match self.making.what {
            Making::Footprint => ("New footprint from package", self.package_questions(window, cx)),
            Making::Symbol => ("New symbol from pins", self.pin_questions(window, cx)),
        };
        let scroll = self.scroll("making");
        let asked = div().pl(px(INSET)).pr(px(18.)).pb(px(16.)).children(asked);
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(
                scroller("making", &scroll, asked)
                    .flex_none()
                    .w(px(ASKED.min(wide * 0.45)))
                    .h_full(),
            )
            .child(self.made_side(cx));
        let whole = self
            .window_frame("making window", title, wide, cx)
            .h(px(high))
            .child(body)
            .child(self.making_foot(cx));
        div().child(whole)
    }

    /// The drawings of what was made, and the words about it.
    fn made_side(&mut self, cx: &mut Context<Self>) -> Div {
        if let Some(made) = &self.making.made {
            self.dress_stage(StageOf::Making, &made.bench().board, cx);
        } else {
            self.dress_stage(StageOf::Making, &Default::default(), cx);
        }
        let is_there = self.making.made.is_some();
        let is_old = self.making.wrong.is_some();
        let has_body = self.making.made.as_ref().is_some_and(Made::has_body);
        let drawings: Vec<Div> = match (&self.making.stage, self.making.what) {
            (None, _) => vec![],
            (Some(stage), Making::Symbol) => {
                let missing = (!is_there).then_some("Paste a table of pins to see the symbol");
                let symbol = self.figure(StageOf::Making, stage, Drawing::Symbol, missing, cx);
                vec![div().flex().flex_1().min_h_0().child(symbol)]
            }
            (Some(stage), Making::Footprint) => {
                let missing = (!is_there).then_some("No pads yet");
                let footprint = self.figure(StageOf::Making, stage, Drawing::Footprint, missing, cx);
                let missing = (is_there && !has_body).then_some("No 3D model for this package");
                let model = self.figure(StageOf::Making, stage, Drawing::Model, missing, cx);
                vec![
                    div().flex().flex_1().min_h_0().child(footprint),
                    div().flex().flex_none().h(px(MODEL)).child(model),
                ]
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .pt(px(8.))
            .pr(px(INSET))
            // What is on show is not what is typed.
            .children(
                drawings
                    .into_iter()
                    .map(|drawing| drawing.when(is_old, |s| s.opacity(0.4))),
            )
            .child(self.words_on_made())
    }

    /// Why nothing can be made of what is typed, or how the part was made.
    fn words_on_made(&self) -> Div {
        let theme = &self.theme;
        let words = div()
            .debug_selector(|| "making words".into())
            .flex_none()
            // Room for most of what is said, so that the drawing keeps its size.
            .min_h(px(54.))
            .pt(px(4.));
        if let Some(why) = &self.making.wrong {
            let mark = severity_mark(Severity::Error, theme).mt(px(5.));
            let line = div().flex().gap(px(8.)).child(mark);
            return words
                .text_color(theme.ink)
                .child(line.child(div().flex_1().min_w_0().child(why.clone())));
        }
        let notes = self.making.made.iter().flat_map(|made| made.notes());
        words
            .text_color(theme.ink2)
            .children(notes.map(|note| div().child(note.clone())))
    }

    fn making_foot(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let name = match self.making.what {
            Making::Footprint => "Create footprint",
            Making::Symbol => "Create symbol",
        };
        let create = main_button("makeIt", name, theme).debug_selector(|| "make it".into());
        let create = match self.making.made.is_some() && self.making.wrong.is_none() {
            true => create.on_click(cx.listener(|this, _, window, cx| this.open_made(window, cx))),
            false => create.opacity(0.45),
        };
        let cancel = button("makeCancel", "Cancel", theme)
            .debug_selector(|| "Cancel".into())
            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(6.))
            .mt(px(12.))
            .px(px(INSET))
            .child(cancel)
            .child(create)
    }

    /// A line of plain words among what is asked.
    pub(super) fn making_hint(&self, words: &'static str) -> AnyElement {
        div()
            .mb(px(8.))
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .child(words)
            .into_any_element()
    }
}

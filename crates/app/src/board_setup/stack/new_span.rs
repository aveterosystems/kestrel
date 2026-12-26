//! Putting together a via span to add: its two layers, and how it is made.

use ecad_edit::StackEdit;
use ecad_model::{Board, LayerId, ViaSpan};
use gpui::{Context, Div, IntoElement, ParentElement, Styled, div, prelude::*, px};

use super::spans::is_too_deep;
use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{button, chooser, opens},
    workspace::Workspace,
};

/// How a hole is made.
const MADE: [(&str, bool); 2] = [("Drilled", false), ("Microvia", true)];

impl Workspace {
    /// The line under the table where another one is put together.
    pub(super) fn new_span(&self, cx: &mut Context<Self>) -> Div {
        let span = self.span_to_add();
        let (from, to) = span.layers;
        let made = MADE
            .iter()
            .find(|made| made.1 == span.is_micro)
            .map_or("", |made| made.0);
        let add = button("add span", "Add span", &self.theme)
            .debug_selector(|| "add span".into())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_stack(StackEdit::AddSpan(span), cx);
                (this.stack_page.span, this.stack_page.new_span) = (Some(in_order(span)), None);
            }));
        let made = self.span_chooser("span made", "How it is made", made.to_owned(), cx, |this| {
            let now = this.span_to_add();
            let line = |(name, is_micro)| {
                let act = move |this: &mut Self, _: &mut _, cx: &mut Context<Self>| {
                    this.take_span(ViaSpan { is_micro, ..now }, cx)
                };
                Some(MenuLine::new(name, act).on(now.is_micro == is_micro))
            };
            MADE.map(line).into()
        });
        let layer = |layer| self.design.layer_name(layer).to_owned();
        let from = self.span_chooser("span from", "From", layer(from), cx, |this| this.lines_of_layers(true));
        let to = self.span_chooser("span to", "To", layer(to), cx, |this| this.lines_of_layers(false));
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .mt(px(6.))
            .pt(px(10.))
            .px(px(9.))
            .border_t_1()
            .border_color(self.theme.line)
            .child("From")
            .child(from)
            .child("to")
            .child(to)
            .child(made)
            .child(div().flex_1())
            .child(add)
    }

    /// A button that shows a choice and opens the list of the others.
    pub(super) fn span_chooser(
        &self,
        id: &'static str,
        name: &'static str,
        now: String,
        cx: &mut Context<Self>,
        lines: fn(&Self) -> Vec<Option<MenuLine>>,
    ) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let button = chooser(id, name, now, theme)
            .debug_selector(|| id.into())
            .h(px(27.))
            .px(px(9.))
            .border_1()
            .border_color(theme.line)
            .bg(theme.field);
        opens(button, cx, move |this, at, window, cx| {
            let lines = lines(this);
            this.open_overlay(OverlayContent::Menu(lines, None), at, window, cx);
        })
    }

    /// Every copper layer, for one end of the span to add.
    fn lines_of_layers(&self, is_from: bool) -> Vec<Option<MenuLine>> {
        let (from, to) = self.span_to_add().layers;
        let line = |&layer: &LayerId| {
            let layers = if is_from { (layer, to) } else { (from, layer) };
            let act = move |this: &mut Self, _: &mut _, cx: &mut Context<Self>| {
                let span = usual_make(&this.design.board, layers);
                this.take_span(span, cx);
            };
            let is_on = layer == if is_from { from } else { to };
            Some(MenuLine::new(self.design.layer_name(layer).to_owned(), act).on(is_on))
        };
        self.design.facts.copper.iter().map(line).collect()
    }

    fn take_span(&mut self, span: ViaSpan, cx: &mut Context<Self>) {
        self.stack_page.new_span = Some(span);
        cx.notify();
    }

    /// The one that is being put together: at first the uppermost two neighbours that have no span yet.
    fn span_to_add(&self) -> ViaSpan {
        let copper = &self.design.facts.copper;
        let is_there = |span: &ViaSpan| copper.contains(&span.layers.0) && copper.contains(&span.layers.1);
        let usual = |pair: &[LayerId]| usual_make(&self.design.board, (pair[0], pair[1]));
        let known = self.spans();
        let first = || copper.windows(2).map(usual).find(|span| !known.contains(span));
        let chosen = self.stack_page.new_span.filter(is_there).or_else(first);
        chosen.unwrap_or_else(|| usual_make(&self.design.board, (LayerId(0), LayerId(1))))
    }
}

fn in_order(span: ViaSpan) -> ViaSpan {
    let (a, b) = span.layers;
    ViaSpan {
        layers: (a.min(b), a.max(b)),
        ..span
    }
}

/// A span as it is usually made: with a laser where that reaches.
fn usual_make(board: &Board, layers: (LayerId, LayerId)) -> ViaSpan {
    let micro = ViaSpan { layers, is_micro: true };
    let is_next = layers.0.0.abs_diff(layers.1.0) == 1;
    ViaSpan {
        is_micro: is_next && board.copper().count() > 2 && !is_too_deep(board, micro),
        ..micro
    }
}

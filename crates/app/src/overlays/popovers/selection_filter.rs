//! What clicks and boxes can select.

use gpui::{AnyElement, Context, IntoElement, Styled, div, prelude::*, px};

use crate::{
    drawings::shows::SELECTABLE,
    widgets::{button, quiet, tick},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn selection_filter_popover(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let mut out = vec![self.popover_heading("Clicks and boxes select").into_any_element()];
        for (i, name) in SELECTABLE.into_iter().enumerate() {
            out.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        tick(name, name, self.board_shows.filter[i], theme).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.board_shows.filter[i] = !this.board_shows.filter[i];
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        quiet(("only", i), "Only", false, theme).on_click(cx.listener(move |this, _, _, cx| {
                            this.board_shows.filter = std::array::from_fn(|k| k == i);
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
        }
        out.push(
            button("every", "Everything", theme)
                .mt(px(8.))
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.board_shows.filter = [true; 5];
                    cx.notify();
                }))
                .into_any_element(),
        );
        out
    }
}

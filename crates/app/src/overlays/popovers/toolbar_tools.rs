//! Which tools the toolbar shows.

use gpui::{AnyElement, Context, IntoElement, Styled, div, prelude::*, px};

use crate::{
    widgets::tick,
    workspace::{View, Workspace},
};

impl Workspace {
    pub(super) fn toolbar_tools_popover(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let layout = &self.settings.layout;
        let set = if self.view == View::Schematic {
            crate::shell::toolbar::SHEET_TOOLS
        } else {
            crate::shell::toolbar::BOARD_TOOLS
        };
        let mut out = vec![self.popover_heading("On the toolbar").into_any_element()];
        out.extend(set.into_iter().filter(|id| *id != "select").map(|id| {
            tick(
                id,
                crate::shell::toolbar::tool_name(id),
                !layout.hidden_tools.contains(id),
                theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let hidden = &mut this.settings.layout.hidden_tools;
                if !hidden.remove(id) {
                    hidden.insert(id.to_owned());
                }
                this.save_settings_soon(cx);
                cx.notify();
            }))
            .into_any_element()
        }));
        out.push(self.popover_heading("Look").into_any_element());
        out.push(
            tick("names", "Show the names", layout.tool_names, theme)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.layout.tool_names = !this.settings.layout.tool_names;
                    this.save_settings_soon(cx);
                    cx.notify();
                }))
                .into_any_element(),
        );
        out.push(
            div()
                .mt(px(8.))
                .text_color(theme.ink3)
                .child("Everything stays in the menus and search.")
                .into_any_element(),
        );
        out
    }
}

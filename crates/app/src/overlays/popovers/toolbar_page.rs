//! Which tools the toolbar shows.

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use crate::{
    commands::groups::{BOARD_TOOLS, SHEET_TOOLS, Tools},
    widgets::{heading, tick},
    workspace::{View, Workspace},
};

impl Workspace {
    pub(super) fn toolbar_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let layout = &self.settings.layout;
        let set = if self.view == View::Schematic {
            SHEET_TOOLS
        } else {
            BOARD_TOOLS
        };
        let mut out: Vec<_> = self.tool_ticks(set, cx).into_iter().map(|(_, tick)| tick).collect();
        out.push(heading("Look").into_any_element());
        out.push(
            tick("names", "Show the names", layout.tool_names, theme)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.layout.tool_names = !this.settings.layout.tool_names;
                    this.save_settings_soon(cx);
                    cx.notify();
                }))
                .into_any_element(),
        );
        out
    }

    /// A switch for each tool that may be left out of the toolbar, with its name.
    pub(crate) fn tool_ticks(&self, tools: &[Tools], cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let hidden = &self.settings.layout.hidden_tools;
        let tick = |tools: &Tools| {
            let (id, name) = (tools.key(), tools.name);
            let tick =
                tick(id, name, !hidden.contains(id), &self.theme).on_click(cx.listener(move |this, _, _, cx| {
                    let hidden = &mut this.settings.layout.hidden_tools;
                    if !hidden.remove(id) {
                        hidden.insert(id.to_owned());
                    }
                    this.save_settings_soon(cx);
                    cx.notify();
                }));
            (name, tick.into_any_element())
        };
        tools.iter().filter(|tools| tools.key() != "select").map(tick).collect()
    }
}

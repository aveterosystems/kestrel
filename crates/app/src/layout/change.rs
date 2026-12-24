//! Changing the layout of the window, and saving one under a name.

use gpui::{Context, Window};

use crate::{
    layout::{Layout, Panel, Side},
    widgets::{EASE, name_from},
    workspace::Workspace,
};

impl Workspace {
    /// Changes the layout and lets everything slide to its new place.
    pub(crate) fn change_layout(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Layout)) {
        change(&mut self.settings.layout);
        self.sliding.next = Some((320, EASE));
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// Whether the panels of a side are on show.
    pub(crate) fn shows_side(&self, side: Side) -> bool {
        !self.settings.layout.off[side as usize] && !self.settings.layout.groups(side).is_empty()
    }

    pub(crate) fn toggle_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.layout.groups(side).is_empty() {
            if self.settings.layout.zones[side as usize].contains(&Panel::Tables) {
                self.open_tables(window, cx);
                return;
            }
            self.flash("No panels there. Drag one over, or pick one from the Window menu.", cx);
            return;
        }
        self.change_layout(cx, |l| l.off[side as usize] = !l.off[side as usize]);
    }

    /// Keeps the row size and what is left out as they are, since those are taste and not place.
    pub(crate) fn use_layout(&mut self, to: Layout, cx: &mut Context<Self>) {
        self.change_layout(cx, |l| {
            let old = std::mem::replace(l, to);
            l.compact = old.compact;
            if l.hidden_tools.is_empty() {
                l.hidden_tools = old.hidden_tools;
            }
            l.tool_names |= old.tool_names;
            if l.left_out.is_empty() {
                l.left_out = old.left_out;
            }
        });
    }

    pub(crate) fn save_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = name_from(&self.inputs.layout, window, cx) {
            self.settings.layouts.insert(name.clone(), self.settings.layout.clone());
            self.save_settings_soon(cx);
            self.flash(format!("Saved the layout {name}."), cx);
        }
    }
}

//! Changing the layout of the window, and saving one under a name.

use gpui::{Context, Window};

use crate::{
    layout::{Layout, Panel, Side},
    widgets::{EASE, name_from},
    workspace::Workspace,
};

impl Workspace {
    /// Changes the layout and lets everything slide to its new place. A panel this opens gets room.
    pub(crate) fn change_layout(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Layout)) {
        // Read off the last frame. Before the first there is no height, and nothing is folded.
        let high = self.frame.bar.h + self.frame.stage.h;
        let layout = &mut self.settings.layout;
        let was = layout.clone();
        let before = layout.open_at_the_sides();
        change(layout);
        for opened in layout.open_at_the_sides() {
            if !before.contains(&opened) {
                layout.make_room_for(opened, high);
            }
        }
        self.rules_follow(cx);
        self.leave_start_page(&was);
        self.slide_to_layout(cx);
    }

    fn slide_to_layout(&mut self, cx: &mut Context<Self>) {
        self.sliding.next = Some((320, EASE));
        self.save_settings_soon(cx);
        // What is plotted is marked on the sheets only while the panel can be seen.
        self.follow_sheet_style(cx);
        cx.notify();
    }

    /// Whether the panels of a side are on show.
    pub(crate) fn shows_side(&self, side: Side) -> bool {
        self.settings.layout.shows(side)
    }

    pub(crate) fn toggle_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let layout = &self.settings.layout;
        if layout.shows(side) {
            return self.change_layout(cx, |l| l.off[side as usize] = true);
        }
        // With every panel of it closed there is nothing to bring back, so the first one opens.
        let first = layout.buttons(side).first().map(|button| button.panel());
        match first.filter(|_| layout.open_on(side).is_empty()) {
            Some(first) => self.toggle_panel(first, window, cx),
            None if first.is_some() => self.change_layout(cx, |l| l.off[side as usize] = false),
            None => self.flash("No panels there. Drag one over from another side.", cx),
        }
    }

    /// Opens a panel, or closes it to its button if it can be seen.
    pub(crate) fn toggle_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.layout.is_seen(panel) {
            self.change_layout(cx, |l| l.close(panel));
        } else if panel == Panel::Tables {
            self.open_tables(window, cx);
        } else {
            self.change_layout(cx, |l| l.show(panel, true));
        }
    }

    /// Keeps the row size, what is left out and which sections are folded as they are, since those are taste and not place.
    pub(crate) fn use_layout(&mut self, to: Layout, cx: &mut Context<Self>) {
        let l = &mut self.settings.layout;
        let old = std::mem::replace(l, to);
        l.simulating = old.simulating;
        l.assistant = old.assistant;
        l.compact = old.compact;
        l.crowded = old.crowded;
        l.tool_names = old.tool_names;
        l.last_tools = old.last_tools;
        if l.hidden_tools.is_empty() {
            l.hidden_tools = old.hidden_tools;
        }
        if l.left_out.is_empty() {
            l.left_out = old.left_out;
        }
        if l.sections.is_empty() {
            l.sections = old.sections;
        }
        self.slide_to_layout(cx);
    }

    pub(crate) fn save_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = name_from(&self.inputs.layout, window, cx) {
            self.settings.layouts.insert(name.clone(), self.settings.layout.clone());
            self.save_settings_soon(cx);
            self.flash(format!("Saved the layout {name}."), cx);
        }
    }
}

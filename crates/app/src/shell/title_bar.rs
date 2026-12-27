//! The top of the window: the menus, the views, the name of the design and the search.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, MouseButton, ParentElement, Styled, Window, div, prelude::*, px,
};

use crate::{
    layout::arrange::TITLE,
    shell::window_buttons::window_buttons,
    widgets::{chooser, icon, icons, opens, press, tip, wash},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let wide = f32::from(window.viewport_size().width);
        let is_start = self.shows_start();
        let mac = cfg!(target_os = "macos");
        // As far right of the buttons of a Mac's window, which end at 76, as they are from its edge.
        let start = if mac && !window.is_fullscreen() { 92. } else { 24. };
        let footprint = self.footprint.open.as_deref().filter(|_| self.in_footprint());
        let symbol = self.symbol.open.as_deref().filter(|_| self.in_symbol());
        let part = footprint.map(|f| f.has_changes()).or(symbol.map(|s| s.has_changes()));
        let state = match (&self.file, self.has_changes()) {
            _ if part == Some(true) => "Edited",
            _ if part.is_some() => "Saved",
            (None, _) => "Example",
            (_, true) => "Edited",
            _ => "Saved",
        };
        div()
            .id("title")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TITLE))
            .flex()
            .items_center()
            .pr(px(self.settings.layout.gap()))
            .on_mouse_down(MouseButton::Left, |e, window, _| {
                if e.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    // Gives way in a small window with a wide left side, so that the search stays in reach.
                    .flex_basis(px(self.first_tab_from()))
                    .pl(px(start))
                    .when(self.own_menus, |s| s.pr(px(12.)).child(self.menu_bar(wide, cx))),
            )
            .children((!is_start).then(|| self.view_tabs(self.own_menus && wide < 1200., cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .when(!is_start && (!self.own_menus || wide > 1440.), |s| {
                        s.px(px(16.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.5))
                                    .child(footprint.map_or_else(|| self.design.name.to_string(), |f| f.name())),
                            )
                            .child(self.save_state(state, cx))
                    }),
            )
            .child(self.find_button(wide <= if self.own_menus { 1440. } else { 1160. }, cx))
            .when(cfg!(not(target_os = "macos")), |s| s.child(window_buttons(self, cx)))
    }

    /// Whether everything is saved. For a project it is also where a version of it is saved from.
    fn save_state(&self, state: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        if self.file.is_none() || self.in_library_editor() {
            return div().text_color(theme.ink3).pt(px(1.)).child(state).into_any_element();
        }
        let button = chooser("save state", format!("{state}. Save a version"), state, theme)
            .flex_none()
            .h(px(24.))
            .px(px(4.))
            .text_color(theme.ink3)
            .tooltip(tip(theme, "Save a version", self.keys.text("version")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        opens(button, cx, |this, at, window, cx| {
            this.ask_for_version(Some(at), window, cx)
        })
        .into_any_element()
    }

    /// Opens the palette. In a narrow window only its icon shows.
    fn find_button(&self, short: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let over = theme.ink2;
        press("find", "Search or run a command", theme)
            .debug_selector(|| "find".into())
            .h(px(30.))
            .px(px(10.))
            .gap(px(8.))
            .mr(px(4.))
            .rounded(px(8.))
            .text_color(theme.ink3)
            .hover(move |s| s.text_color(over))
            .child(wash(theme.ink.opacity(0.06), 8.))
            .child(icon(icons::SEARCH))
            .when(!short, |s| {
                s.child(div().relative().child("Search or run a command"))
                    .child(div().relative().child(self.keys.text("find")))
            })
            .when(short, |s| {
                s.tooltip(tip(theme, "Search or run a command", self.keys.text("find")))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.run("find", window, cx)))
    }
}

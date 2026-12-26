//! The top of the window: the menus, the name of the design and the views.

use gpui::{Context, FontWeight, IntoElement, MouseButton, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    layout::arrange::TITLE,
    shell::window_buttons::window_buttons,
    widgets::{Seg, choice, icon, icons, press, seg, tip, wash},
    workspace::{View, Workspace},
};

/// The views, of which the editors' are only there while something is open in them.
const VIEWS: [(View, &str); 6] = [
    (View::Schematic, "Schematic"),
    (View::Split, "Split"),
    (View::Board, "Board"),
    (View::Simulate, "Simulate"),
    (View::Footprint, "Footprint"),
    (View::Symbol, "Symbol"),
];

impl Workspace {
    pub(crate) fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme.clone();
        let wide = f32::from(window.viewport_size().width);
        let mac = cfg!(target_os = "macos");
        let start = if mac && !window.is_fullscreen() { 86. } else { 24. };
        let footprint = self.footprint.open.as_deref().filter(|_| self.in_footprint());
        let symbol = self.symbol.open.as_deref().filter(|_| self.in_symbol());
        let part = footprint.map(|f| f.has_changes()).or(symbol.map(|s| s.has_changes()));
        let state = match (&self.file, self.has_changes()) {
            _ if part == Some(true) => "Edited",
            _ if part.is_some() => "Saved",
            _ if self.has_nothing_open() => "",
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
            .gap(px(16.))
            .pl(px(16.))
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
                    .flex_grow_1()
                    .flex_basis(px(0.))
                    // The views leave the middle before a menu is cut off.
                    .when(!self.own_menus, |s| s.min_w_0())
                    // Inside a child, so the pad does not push the views off the middle.
                    .child(div().flex_none().w(px(start - 24.)))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(self.own_menus, |s| s.child(self.menu_bar(wide, cx)))
                    .when(!self.own_menus || wide > 1600., |s| {
                        s.min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.5))
                                    .child(footprint.map_or_else(|| self.design.name.to_string(), |f| f.name())),
                            )
                            .child(div().text_color(theme.ink3).pt(px(1.)).child(state))
                    }),
            )
            .child(self.view_choice(cx))
            .child(
                div()
                    .flex_grow_1()
                    .flex_basis(px(0.))
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(4.))
                    .child(self.find_button(wide <= if self.own_menus { 1300. } else { 1160. }, cx))
                    .when(cfg!(not(target_os = "macos")), |s| s.child(window_buttons(self, cx))),
            )
    }

    fn view_choice(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let open = |v: &&(View, &str)| match v.0 {
            View::Footprint => self.footprint.open.is_some(),
            View::Symbol => self.symbol.open.is_some(),
            _ => true,
        };
        let views: Vec<View> = VIEWS.iter().filter(open).map(|v| v.0).collect();
        let names = VIEWS.iter().filter(open).map(|v| choice(v.1)).collect();
        let on = views.iter().position(|v| *v == self.view);
        seg("views", Seg::Big, names, on, &self.theme, cx, move |this, i, _, cx| {
            if let Some(view) = views.get(i) {
                this.set_view(*view, cx);
            }
        })
        .debug_selector(|| "views".into())
        .aria_label("Views")
        // Or the press would start moving the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
            .bg(theme.panel)
            .shadow(theme.edge())
            .text_color(theme.ink3)
            .hover(move |s| s.text_color(over))
            .child(wash(theme.raised, 8.))
            .child(icon(icons::SEARCH))
            .when(!short, |s| {
                s.flex_shrink_1()
                    .w(px(270.))
                    .min_w_0()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child("Search or run a command"),
                    )
                    .child(div().relative().child(self.keys.text("find")))
            })
            .when(short, |s| {
                s.tooltip(tip(theme, "Search or run a command", self.keys.text("find")))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.run("find", window, cx)))
    }
}

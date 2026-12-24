//! The top of the window: the menus, the name of the design and the views.

use gpui::{Context, FontWeight, IntoElement, MouseButton, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    layout::arrange::TITLE,
    shell::window_buttons::window_buttons,
    simulate::ResultKind,
    widgets::{Seg, choice, icon, icons, press, seg, tip, wash},
    workspace::{View, Workspace},
};

const VIEWS: [(View, &str); 4] = [
    (View::Schematic, "Schematic"),
    (View::Split, "Split"),
    (View::Board, "Board"),
    (View::Simulate, "Simulate"),
];

pub(super) const SIMS: [(ResultKind, &str); 4] = [
    (ResultKind::Drop, "Voltage drop"),
    (ResultKind::Current, "Current"),
    (ResultKind::Heat, "Heat"),
    (ResultKind::Signals, "Signals"),
];

impl Workspace {
    pub fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme.clone();
        let wide = f32::from(window.viewport_size().width);
        let mac = cfg!(target_os = "macos");
        let start = if mac && !window.is_fullscreen() { 86. } else { 24. };
        let short_find = wide <= 1160.;
        let state = if self.file.is_some() { "Saved" } else { "Example" };
        let over = theme.ink2;

        let on = VIEWS.iter().position(|v| v.0 == self.view);
        let views = seg(
            "views",
            Seg::Big,
            VIEWS.iter().map(|v| choice(v.1)).collect(),
            on,
            &theme,
            cx,
            |this, i, _, cx| this.set_view(VIEWS[i].0, cx),
        )
        .aria_label("Views")
        // Or the press would start moving the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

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
                    .min_w_0()
                    // Inside a child, so the pad does not push the views off the middle.
                    .child(div().flex_none().w(px(start - 24.)))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(self.own_menus, |s| s.child(self.menu_bar(cx)))
                    .when(!self.own_menus || wide > 1600., |s| {
                        s.min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.5))
                                    .child(self.design.name.clone()),
                            )
                            .child(div().text_color(theme.ink3).pt(px(1.)).child(state))
                    }),
            )
            .child(views)
            .child(
                div()
                    .flex_grow_1()
                    .flex_basis(px(0.))
                    .min_w(px(40.))
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        press("find", "Search or run a command", &theme)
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
                            .when(!short_find, |s| {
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
                            .when(short_find, |s| {
                                s.tooltip(tip(&theme, "Search or run a command", self.keys.text("find")))
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| this.run("find", window, cx))),
                    )
                    .when(cfg!(not(target_os = "macos")), |s| s.child(window_buttons(&theme))),
            )
    }
}

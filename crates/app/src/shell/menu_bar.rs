//! The menu bar, drawn in the window where the system has none of its own.

use gpui::{
    Context, FontWeight, HitboxBehavior, IntoElement, MouseButton, ParentElement, Role, Styled, canvas, div,
    prelude::*, px,
};

use crate::{
    NAME,
    commands::menus::MENUS,
    widgets::{opens, press, wash},
    workspace::Workspace,
};

impl Workspace {
    /// The menus, where the system has no bar of its own for them.
    pub(super) fn menu_bar(&self, wide: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let open = self.open_bar_menu();
        let (ml, view) = (if cfg!(target_os = "macos") { 0. } else { -8. }, cx.entity());
        let beside = if wide < 1100. { 5. } else { 7. };
        div()
            .id("menus")
            .role(Role::MenuBar)
            .flex()
            .flex_none()
            .ml(px(ml))
            .children(MENUS.iter().enumerate().map(|(i, (name, _))| {
                let me = open == Some(i);
                let (button, view) = (press(("menu", i), *name, theme), view.clone());
                opens(button, cx, move |this, at, window, cx| {
                    if this.open_bar_menu() == Some(i) {
                        this.close_overlay(window, cx);
                    } else {
                        this.open_menu_bar(i, at, window, cx);
                    }
                })
                .role(Role::MenuItem)
                .aria_expanded(me)
                .h(px(24.))
                .px(px(beside))
                .debug_selector(|| format!("menu {name}"))
                .rounded(px(6.))
                .when(i == 0, |s| s.font_weight(FontWeight::SEMIBOLD))
                .when(me, |s| s.bg(theme.pick))
                .hover(|s| s)
                .child(wash(theme.raised, 6.))
                .child(div().relative().child(if i == 0 { NAME } else { name }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // With one menu open, passing over another opens that one.
                .child(
                    canvas(
                        |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
                        move |b, hit, window, _| {
                            if open.is_some_and(|o| o != i) {
                                window.on_mouse_event(move |_: &gpui::MouseMoveEvent, phase, window, cx| {
                                    if phase.bubble() && hit.is_hovered(window) {
                                        view.update(cx, |this, cx| {
                                            this.open_menu_bar(i, crate::widgets::rect(b), window, cx);
                                        });
                                    }
                                });
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            }))
    }
}

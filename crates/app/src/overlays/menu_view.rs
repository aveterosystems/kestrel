//! Drawing a menu, and beside it the lines that one of its lines leads to.

use gpui::{
    Anchor, AnyElement, Context, Div, MouseButton, MouseMoveEvent, Role, Stateful, Styled, Window, anchored, canvas,
    deferred, div, point, prelude::*, px,
};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{MENU, floating, icon, icons, rect},
    workspace::Workspace,
};

/// How far the lines are from the edge of the menu.
const EDGE: f32 = 6.;
/// How wide a menu of commands is at least.
const WIDE: f32 = 224.;
/// From this width on, what a menu opens from is a box to choose in, and the menu is as wide as that.
const BOX: f32 = 150.;

impl Workspace {
    pub(super) fn menu_view(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(overlay) = &self.overlay else { return div() };
        let OverlayContent::Menu(list, bar) = &overlay.what else {
            return div();
        };
        let commands = bar.is_some() || overlay.at.w == 0. || (list.len() > 6 && overlay.at.w < BOX);
        let wide = if commands { WIDE } else { overlay.at.w.max(116.) };
        div().child(self.menu_body(list, overlay.at_row, false, window, cx).min_w(px(wide)))
    }

    /// The lines beside the menu, on whichever side of it has room.
    pub(super) fn branch_view(&mut self, seen: f32, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let overlay = self.overlay.as_ref()?;
        let (branch, under) = (overlay.branch?, overlay.branch_line()?);
        let at = under.at.get();
        let opens_left = at.right() + WIDE + 24. > f32::from(window.viewport_size().width);
        let (corner, x) = match opens_left {
            true => (Anchor::TopRight, at.x - 2.),
            false => (Anchor::TopLeft, at.right() + 2.),
        };
        let body = self
            .menu_body(&under.lines, branch.at_row, true, window, cx)
            .min_w(px(WIDE))
            .opacity(seen)
            .text_size(px(12.5))
            .line_height(px(17.5))
            .when(overlay.closing.is_none(), |s| {
                s.occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            });
        let place = anchored()
            .anchor(corner)
            .position(point(px(x), px(at.y - EDGE)))
            .snap_to_window_with_margin(px(8.))
            .child(body);
        if let Some(overlay) = &mut self.overlay {
            overlay.opens_left = opens_left;
        }
        Some(deferred(place).with_priority(1).into_any_element())
    }

    fn menu_body(
        &self,
        list: &[Option<MenuLine>],
        at_row: Option<usize>,
        beside: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let mut body = floating(theme, MENU)
            .id(if beside { "menu beside" } else { "menu" })
            .role(Role::Menu)
            .aria_label("Actions")
            .max_h(px(f32::from(window.viewport_size().height) - 60.))
            .overflow_y_scroll()
            .p(px(EDGE));
        for (i, item) in list.iter().enumerate() {
            let Some(item) = item else {
                body = body.child(div().h(px(1.)).my(px(6.)).mx(px(10.)).bg(theme.line));
                continue;
            };
            body = body.child(self.menu_line(i, item, (at_row == Some(i), beside), cx));
        }
        body
    }

    fn menu_line(
        &self,
        i: usize,
        item: &MenuLine,
        (chosen, beside): (bool, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        if item.head {
            return div()
                .px(px(10.))
                .py(px(4.))
                .text_color(theme.ink3)
                .child(item.name.clone())
                .into_any_element();
        }
        let can = item.act.is_some();
        let on = can && chosen;
        let selector = item.name.clone();
        let picture = item.picture.or(item.on.then_some(icons::TICK));
        let under = item.under.clone();
        div()
            .id(i)
            .debug_selector(move || format!("line {selector}"))
            .role(Role::MenuItem)
            .aria_label(item.name.clone())
            .when(!can, |s| s.aria_description("Not available"))
            .aria_keyshortcuts(item.keys.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.))
            .pl(px(12.))
            .pr(px(10.))
            .rounded(px(7.))
            .whitespace_nowrap()
            .when(!can, |s| s.text_color(theme.ink3))
            .when(can, |s| s.cursor_pointer())
            .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
            .child(
                div()
                    .w(px(if item.picture.is_some() { 24. } else { 18. }))
                    .flex_none()
                    .text_color(if item.on { theme.act } else { theme.ink2 })
                    .children(picture.map(|picture| icon(picture).size(px(14.)))),
            )
            .child(div().flex_1().child(item.name.clone()))
            .child(div().pl(px(24.)).text_color(theme.ink3).child(item.keys.clone()))
            .when_some(under, |line, under| {
                line.aria_expanded(chosen)
                    .child(
                        div()
                            .text_color(theme.ink3)
                            .child(icon(icons::CARET_SHUT).size(px(14.))),
                    )
                    .child(
                        canvas(move |b, _, _| under.at.set(rect(b)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
            })
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if let Some(overlay) = &mut this.overlay {
                    overlay.point_at(i, beside, event.position);
                    cx.notify();
                }
            }))
            // On release, so one press can open the menu, slide down it and let go.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| this.run_menu_line(i, beside, window, cx)),
            )
            .into_any_element()
    }
}

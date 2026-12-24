//! Drawing whatever is open, where it belongs: under its button, or in the middle over a dimmed window.

use gpui::{
    Anchor, AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, Styled, Window, anchored, div, point,
    prelude::*, px,
};
use gpui_base::{FocusTrapElement, motion::Easing};

use crate::{
    layout::arrange::TITLE,
    overlays::OverlayContent,
    widgets::{POP, icon_button, icons, progress},
    workspace::Workspace,
};

impl Workspace {
    pub fn overlay_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let overlay = self.overlay.as_ref()?;
        let (mut seen, mut rise) = (
            progress(overlay.since, 200, window, cx),
            POP.sample(progress(overlay.since, 300, window, cx)),
        );
        if let Some(at) = overlay.closing {
            let p = progress(at, 130, window, cx);
            if p >= 1. {
                self.overlay = None;
                return None;
            }
            seen *= 1. - p;
            rise = 1.;
        }
        let seen = Easing::EaseOut.sample(seen);
        let (at, focus, closing) = (overlay.at, overlay.focus.clone(), overlay.closing.is_some());
        let (pop, bar) = match &overlay.what {
            OverlayContent::Popover(p) => (Some(*p), None),
            OverlayContent::Menu(_, b) => (None, *b),
            _ => (None, None),
        };
        let screen = window.viewport_size();
        let high = f32::from(screen.height);
        let what = std::mem::discriminant(&overlay.what);
        let is = |w: &OverlayContent| std::mem::discriminant(w) == what;

        let (body, modal) = if is(&OverlayContent::Palette(None)) {
            (self.palette_view(window, cx), Some(68.))
        } else if is(&OverlayContent::Keys) {
            (self.shortcuts_view(window, cx), Some(high * 0.07))
        } else if is(&OverlayContent::About) {
            (self.about_view(cx), Some(high * 0.22))
        } else if let Some(p) = pop {
            (self.popover_view(p, window, cx), None)
        } else {
            (self.menu_view(window, cx), None)
        };

        // Windows drop into place and everything small slides out of its button.
        let shift = -8. * (1. - rise);
        let body = div()
            .id("over")
            .track_focus(&focus)
            .occlude()
            .opacity(seen)
            // Said again here, as what is drawn last does not take these from the window.
            .text_size(px(12.5))
            .line_height(px(17.5))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(body);
        let body = body.focus_trap("trap", &focus);
        let dark = self.theme.dark;
        let layer = div()
            .id("scrim")
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            // The bar of menus stays in reach while one of them is open.
            .top(px(if bar.is_some() { TITLE } else { 0. }))
            .when(!closing, |s| {
                s.occlude().on_any_mouse_down(cx.listener(|this, _, window, cx| {
                    this.close_overlay(window, cx);
                    cx.stop_propagation();
                }))
            });
        let layer = if let Some(top) = modal {
            layer
                .bg(gpui::hsla(0.61, 0.14, 0.025, if dark { 0.42 } else { 0.32 } * seen))
                .flex()
                .justify_center()
                .items_start()
                .px(px(16.))
                .child(div().mt(px(top + shift)).child(body))
        } else {
            // Near the foot of the window there is only room above the button.
            let up = at.y > high * 0.6;
            let gap = if pop.is_some() { 6. } else { 4. };
            let (corner, y, shift) = if up {
                (Anchor::BottomLeft, at.y - gap, -shift)
            } else {
                (Anchor::TopLeft, at.bottom() + gap, shift)
            };
            layer.child(gpui::deferred(
                anchored()
                    .anchor(corner)
                    .position(point(px(at.x), px(y + shift)))
                    .snap_to_window_with_margin(px(8.))
                    .child(body),
            ))
        };
        Some(layer.into_any_element())
    }

    pub(super) fn window_heading(&self, name: &'static str, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .justify_between()
            .items_start()
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(30.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(
                icon_button("close", "Close", icons::CLOSE, false, &self.theme)
                    .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
            )
    }
}

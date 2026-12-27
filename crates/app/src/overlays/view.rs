//! Drawing whatever is open, where it belongs: under its button, or in the middle over a dimmed window.

use gpui::{
    Anchor, AnyElement, Context, Div, IntoElement, MouseButton, Styled, Window, anchored, deferred, div, hsla, point,
    prelude::*, px,
};
use gpui_base::{FocusTrapElement, motion::Easing};

use crate::{
    layout::{Rect, arrange::TITLE},
    overlays::{OverlayContent, window::AROUND},
    widgets::{POP, progress},
    workspace::Workspace,
};

/// How far what a button opens is from it, and how near it may come to the edge of the window.
const FROM_BUTTON: f32 = 6.;
const FROM_EDGE: f32 = 8.;
/// A list in less room than this may cover its button, rather than show only a few lines.
const LEAST_ROOM: f32 = 400.;

/// Near the foot of the window there is only room above the button.
fn opens_up(at: Rect, high: f32) -> bool {
    at.y > high * 0.6
}

/// How tall what a button opens can be in a window so `high`, for the button to stay in sight.
pub(super) fn room_beside(at: Rect, high: f32) -> f32 {
    let beside = if opens_up(at, high) { at.y } else { high - at.bottom() };
    let whole = high - 2. * FROM_EDGE;
    (beside - FROM_BUTTON - FROM_EDGE).max(LEAST_ROOM).min(whole)
}

impl Workspace {
    pub(crate) fn overlay_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(under) = self.overlay.as_mut().and_then(|o| o.under.take()) else {
            return self.one_overlay(window, cx);
        };
        let over = self.overlay.replace(*under);
        let below = self.one_overlay(window, cx);
        let under = std::mem::replace(&mut self.overlay, over);
        let above = self.one_overlay(window, cx);
        if let Some(over) = &mut self.overlay {
            over.under = under.map(Box::new);
        }
        // What lies below keeps its place among the elements, so that nothing in it starts over.
        let above = div().id("above").absolute().inset_0().children(above);
        Some(
            div()
                .absolute()
                .inset_0()
                .children(below)
                .child(above)
                .into_any_element(),
        )
    }

    fn one_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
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
        let in_middle = matches!(
            overlay.what,
            OverlayContent::Export
                | OverlayContent::Update
                | OverlayContent::Setup
                | OverlayContent::Settings
                | OverlayContent::Parts
                | OverlayContent::Making
                | OverlayContent::NewParts
                | OverlayContent::Page
        );
        let screen = window.viewport_size();
        let high = f32::from(screen.height);
        // How far from the top the ones over a dimmed window are.
        let modal = match &overlay.what {
            OverlayContent::Palette(_) => Some(68.),
            OverlayContent::About => Some(high * 0.22),
            // These stand in the middle, as they are as high as what is in them.
            OverlayContent::Export
            | OverlayContent::Update
            | OverlayContent::Setup
            | OverlayContent::Settings
            | OverlayContent::Parts
            | OverlayContent::Making
            | OverlayContent::NewParts
            | OverlayContent::Page => Some(0.),
            OverlayContent::Popover(_) | OverlayContent::Menu(..) | OverlayContent::Footprints => None,
        };
        let (aside, dim) = if matches!(overlay.what, OverlayContent::Update) {
            self.update_aside(window, cx)
        } else {
            (0., 1.)
        };
        let body = self.overlay_body(window, cx);

        // Windows drop into place and everything small slides out of its button.
        let shift = -8. * (1. - rise);
        let body = div()
            .id("over")
            .track_focus(&focus)
            .opacity(seen)
            // Said again here, as what is drawn last does not take these from the window.
            .text_size(px(12.5))
            .line_height(px(17.5))
            // While it fades away a click goes through to what is under it, as it does around it.
            .when(!closing, |s| {
                s.occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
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
                .bg(hsla(0.61, 0.14, 0.025, if dark { 0.42 } else { 0.32 } * seen * dim))
                .flex()
                .justify_center()
                .items_start()
                .when(in_middle, |s| s.items_center().pt(px(TITLE)).pb(px(AROUND)))
                .px(px(AROUND))
                .child(div().relative().left(px(aside)).mt(px(top + shift)).child(body))
        } else {
            let gap = if pop.is_some() { FROM_BUTTON } else { 4. };
            let (corner, y, shift) = if opens_up(at, high) {
                (Anchor::BottomLeft, at.y - gap, -shift)
            } else {
                (Anchor::TopLeft, at.bottom() + gap, shift)
            };
            let place = anchored()
                .anchor(corner)
                .position(point(px(at.x), px(y + shift)))
                .snap_to_window_with_margin(px(FROM_EDGE))
                .child(body);
            layer
                .child(deferred(place))
                .children(self.branch_view(seen, window, cx))
        };
        Some(layer.into_any_element())
    }

    fn overlay_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        match self.overlay.as_ref().map(|o| &o.what) {
            Some(OverlayContent::Palette(_)) => self.palette_view(cx),
            Some(OverlayContent::About) => self.about_view(cx),
            Some(OverlayContent::Update) => self.update_view(window, cx),
            Some(OverlayContent::Setup) => self.setup_view(window, cx),
            Some(OverlayContent::Settings) => self.settings_view(window, cx),
            Some(OverlayContent::Export) => self.export_view(window, cx),
            Some(OverlayContent::Parts) => self.parts_window(window, cx),
            Some(OverlayContent::Making) => self.making_view(window, cx),
            Some(OverlayContent::NewParts) => self.new_parts_view(window, cx),
            Some(OverlayContent::Page) => self.page_view(window, cx),
            Some(OverlayContent::Footprints) => self.footprints_view(window, cx),
            Some(&OverlayContent::Popover(popover)) => self.popover_view(popover, window, cx),
            Some(OverlayContent::Menu(..)) | None => self.menu_view(window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_leaves_its_button_in_sight_while_there_is_room() {
        let button = |y| Rect::new(100., y, 24., 24.);
        assert_eq!(room_beside(button(100.), 900.), 762., "under it");
        assert_eq!(room_beside(button(800.), 900.), 786., "over it");
        // Half way down a small window neither side has room, and in a tiny one there is only the window.
        assert_eq!(room_beside(button(300.), 560.), 400.);
        assert_eq!(room_beside(button(100.), 300.), 284.);
    }
}

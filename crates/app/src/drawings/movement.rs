//! Showing a flat drawing, and moving it with the wheel, a pinch or the keys.

use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, PinchEvent, Pixels, ScrollDelta, ScrollEvent, Styled, div, prelude::*, px,
};

use crate::{
    drawings::{DrawingId, eye::Eye},
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// Canvases filling a pane, one over the other, with everything the pointer does on it.
    pub fn drawing_view(
        &self,
        on: DrawingId,
        canvases: Vec<AnyElement>,
        failed: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = &self.theme;
        let here = self.pointer.spot.is_some_and(|p| p.0 == on) && self.drag.is_none();
        let note = self.under_pointer().filter(|_| here);
        let mut body = div()
            .id("canvas")
            .absolute()
            // Over the pane's own border, which is only seen when it has the focus.
            .inset(px(-2.))
            .cursor(if self.tool == "select" {
                CursorStyle::Arrow
            } else {
                CursorStyle::Crosshair
            })
            .children(canvases)
            .children(failed.map(|why| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(t.ink2)
                    .child(why)
            }))
            .children(note.map(|n| self.pointer_note(n)));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            body = body.on_mouse_down(
                button,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.pointer.over = None;
                    if on == DrawingId::Sheet
                        && button == MouseButton::Left
                        && e.click_count == 2
                        && this.enter_child_sheet(e, cx)
                    {
                        return;
                    }
                    match on {
                        DrawingId::Solid => {
                            let at = this.canvas_position(on, e.position);
                            this.update_board_3d(cx, |s| s.grab(at));
                        }
                        _ => this.move_view(on, cx, Eye::halt),
                    }
                    this.drag = Some(Drag::Drawing {
                        on,
                        button,
                        from: e.position,
                        last: e.position,
                        moved: false,
                        add: e.modifiers.shift,
                        net: e.modifiers.secondary(cx),
                    });
                    cx.notify();
                }),
            );
        }
        body.on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| this.drawing_hovered(on, e.position, cx)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !over && this.drag.is_none() && this.pointer.spot.is_some_and(|p| p.0 == on) {
                    (this.pointer.over, this.pointer.spot) = (None, None);
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
                let at = this.canvas_position(on, e.position);
                let zoom = e.modifiers.control || e.modifiers.platform;
                match e.delta {
                    // A trackpad moves the drawing and a wheel zooms it, unless a key says otherwise.
                    ScrollDelta::Pixels(d) if !zoom => this.pan_view(on, pixels(d), cx),
                    ScrollDelta::Pixels(d) => {
                        let by = f64::from(f32::from(d.y)).clamp(-120., 120.);
                        this.zoom_view(on, at, (by * 0.006).exp(), false, cx);
                    }
                    ScrollDelta::Lines(d) => {
                        let by = f64::from(d.y).clamp(-4., 4.);
                        this.zoom_view(on, at, (by * 0.3).exp(), true, cx);
                    }
                }
                this.drawing_hovered(on, e.position, cx);
            }))
            .on_pinch(cx.listener(move |this, e: &PinchEvent, _, cx| {
                let at = this.canvas_position(on, e.position);
                this.zoom_view(on, at, f64::from(1. + e.delta).max(0.1), false, cx);
            }))
            .into_any_element()
    }

    /// Moves one of the flat drawings.
    pub fn move_view(&self, on: DrawingId, cx: &mut Context<Self>, f: impl FnOnce(&mut Eye)) {
        match on {
            DrawingId::Sheet => self.update_sheet(cx, |b| f(&mut b.eye)),
            DrawingId::Board => self.update_board(cx, |b| f(&mut b.eye)),
            DrawingId::Solid => {}
        }
    }

    pub fn pan_view(&self, on: DrawingId, by: [f64; 2], cx: &mut Context<Self>) {
        match on {
            DrawingId::Solid => self.update_board_3d(cx, |s| s.eye.pan(by)),
            _ => self.move_view(on, cx, |e| e.pan(by)),
        }
    }

    /// Zooms about a place on the canvas, in a step that glides or at once.
    fn zoom_view(&self, on: DrawingId, at: [f64; 2], factor: f64, step: bool, cx: &mut Context<Self>) {
        match on {
            DrawingId::Solid => self.update_board_3d(cx, |s| s.zoom_at(at, factor, step)),
            _ if step => self.move_view(on, cx, |e| e.notch(at, factor)),
            _ => self.move_view(on, cx, |e| e.zoom_at(at, factor)),
        }
    }

    /// Moves a view by the keyboard. True when the key was one of those that do.
    pub fn drawing_key(&mut self, on: DrawingId, chord: &str, cx: &mut Context<Self>) -> bool {
        let step = match chord {
            "Left" => [40., 0.],
            "Right" => [-40., 0.],
            "Up" => [0., 40.],
            "Down" => [0., -40.],
            "PageUp" | "PageDown" => {
                let by = if chord == "PageUp" { 1.25 } else { 0.8 };
                let r = self.sliding.drawn.panes[self.pane_of(on)];
                self.zoom_view(on, [r.w, r.h].map(|v| f64::from(v) / 2.), by, true, cx);
                return true;
            }
            _ => return false,
        };
        self.pan_view(on, step, cx);
        true
    }
}

pub(super) fn pixels(p: gpui::Point<Pixels>) -> [f64; 2] {
    [p.x, p.y].map(|v| f64::from(f32::from(v)))
}

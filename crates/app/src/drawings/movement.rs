//! Showing a flat drawing, and moving it with the wheel, a pinch or the keys.

use gpui::{
    AnyElement, Context, CursorStyle, HoverListenerMode, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, PinchEvent, Pixels, ScrollDelta, ScrollEvent, Styled, Window, div, prelude::*, px,
};

use crate::{
    drawings::{DrawingId, eye::Eye},
    settings::{Pointing, Scrolling},
    workspace::{Drag, Workspace},
};

/// How far a drawing moves for a line of the wheel.
const DOTS_FOR_A_LINE: f64 = 48.;

impl Workspace {
    /// Canvases filling a pane, one over the other, with everything the pointer does on it.
    pub(super) fn drawing_view(
        &self,
        drawing: DrawingId,
        canvases: Vec<AnyElement>,
        failed: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let here = self.pointer.spot.is_some_and(|p| p.0 == drawing) && self.drag.is_none();
        let note = self.under_pointer(cx).filter(|_| here);
        let on_board = drawing == DrawingId::Board && self.pointer_on_board().is_some();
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
                    .text_color(theme.ink2)
                    .child(why)
            }))
            .children(note.map(|n| self.pointer_note(n)))
            .children(self.routing_note().filter(|_| on_board));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            body = body.on_mouse_down(
                button,
                cx.listener(move |this, e, window, cx| this.drawing_pressed(drawing, button, e, window, cx)),
            );
        }
        body.on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
            this.drawing_hovered(drawing, e.position, e.modifiers, cx)
        }))
        // A key must not make it forget where the pointer is, as most tools are used with both.
        .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
            if !over && this.drag.is_none() && this.pointer.spot.is_some_and(|p| p.0 == drawing) {
                (this.pointer.over, this.pointer.spot) = (None, None);
                cx.notify();
            }
        }))
        .on_scroll(cx.listener(move |this, e, _, cx| this.drawing_scrolled(drawing, e, cx)))
        .on_pinch(cx.listener(move |this, e: &PinchEvent, _, cx| {
            let at = this.canvas_position(drawing, e.position);
            this.zoom_view(drawing, at, f64::from(1. + e.delta).max(0.1), false, cx);
        }))
        .into_any_element()
    }

    /// The start of a click, a box or a drag. A double-click on a sheet's box goes into that sheet.
    fn drawing_pressed(
        &mut self,
        drawing: DrawingId,
        button: MouseButton,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer.over = None;
        self.skip_films(cx);
        if (self.in_hand() || self.drags_until_click()) && button != MouseButton::Middle {
            self.drop_carried(drawing, button, e, cx);
            return;
        }
        if drawing == DrawingId::Board && button == MouseButton::Left && e.click_count == 2 && self.tool == "route" {
            return self.end_track_by_click(cx);
        }
        if drawing == DrawingId::Sheet && button == MouseButton::Left && self.sheet_pressed(e, window, cx) {
            return;
        }
        if drawing == DrawingId::Board && button == MouseButton::Left && self.board_pressed(e, window, cx) {
            return;
        }
        match drawing {
            DrawingId::Solid => {
                let at = self.canvas_position(drawing, e.position);
                self.update_board_3d(cx, |s| s.grab(at));
            }
            _ => self.move_view(drawing, cx, Eye::halt),
        }
        self.drag = Some(Drag::Drawing {
            drawing,
            button,
            from: e.position,
            last: e.position,
            moved: false,
            add: e.modifiers.shift,
            net: e.modifiers.secondary(cx) || e.modifiers.alt && drawing == DrawingId::Sheet,
        });
        cx.notify();
    }

    /// A tool works as soon as the button goes down, and so does a double-click: it goes into a child sheet, asks
    /// for another name for a label or other words for a text or a cell, or goes to the title block in the properties. A press on a corner of
    /// a shape that is selected takes it. False when the press may still become a click, a box or a drag.
    fn sheet_pressed(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.drawing_position(DrawingId::Sheet, e.position, cx) else {
            return false;
        };
        let twice = e.click_count == 2;
        if self.draws_on_sheet() {
            self.tool_pressed(at, twice, window, cx);
            return true;
        }
        if self.leave_name_box(window, cx) {
            return true;
        }
        if self.draws_sheet_shape() {
            self.outline_pressed(at, twice, window, cx);
            return true;
        }
        if !twice || self.tool != "select" {
            self.sheet_grip_pressed(at, cx);
            return false;
        }
        if self.enter_child_sheet(e, cx) || self.rename_at(at, window, cx) || self.reword_at(at, window, cx) {
            return true;
        }
        let on_block = self.sheet_thing(at, cx).is_none() && self.is_on_title_block(at);
        if on_block {
            // Or the drawing would take the keyboard.
            window.prevent_default();
            self.open_title_block(cx);
        }
        on_block
    }

    /// A tool that draws on the board works as soon as the button goes down, and a double-click closes the outline. A
    /// double-click on a text opens a box to change what it says. A press on a corner of what is selected takes it, and
    /// the drag that follows moves it. False when the press may still become a click, a box or a drag of something
    /// else.
    fn board_pressed(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.drawing_position(DrawingId::Board, e.position, cx) else {
            return false;
        };
        if self.close_name_box(window, cx) {
            return true;
        }
        if self.draws_outline() {
            self.outline_pressed(at, e.click_count == 2, window, cx);
            return true;
        }
        if e.click_count == 2 && self.tool == "select" && self.can_edit() {
            let under = self.board_thing_at(at, cx).map(crate::workspace::editable);
            if under.is_some_and(|item| self.ask_for_board_words(item, window, cx)) {
                return true;
            }
        }
        self.grip_pressed(at, cx);
        false
    }

    /// The left button leaves what is carried under the pointer, and the right one puts it back.
    fn drop_carried(&mut self, drawing: DrawingId, button: MouseButton, e: &MouseDownEvent, cx: &mut Context<Self>) {
        if button == MouseButton::Right {
            self.put_back(cx);
        } else if self.drafting.carried.is_some() {
            if let Some(place) = self
                .drawing_position(drawing, e.position, cx)
                .filter(|_| drawing == DrawingId::Sheet)
            {
                self.carry_over_sheet(place, e.modifiers, cx);
                self.land_on_sheet(cx);
            }
        } else if drawing == DrawingId::Board
            && let Some(place) = self.drawing_position(drawing, e.position, cx)
        {
            self.carry_to(place, e.modifiers, cx);
            self.land(cx);
        }
    }

    fn drawing_scrolled(&mut self, drawing: DrawingId, e: &ScrollEvent, cx: &mut Context<Self>) {
        let at = self.canvas_position(drawing, e.position);
        let zoom = e.modifiers.control || e.modifiers.platform;
        // macOS turns a wheel held with Shift sideways, so the turn may come as `x`.
        let lines = match e.delta {
            ScrollDelta::Pixels(d) => f32::from(d.y + d.x) / crate::routing::PIXELS_FOR_A_LAYER,
            ScrollDelta::Lines(d) => d.y + d.x,
        };
        // Downwards goes deeper into the board.
        if drawing == DrawingId::Board && zoom && e.modifiers.shift && self.wheel_layer(-lines, cx) {
            return;
        }
        let pointing = self.settings.pointing;
        match e.delta {
            // A trackpad tells how many dots it moved, and a wheel how many lines.
            ScrollDelta::Pixels(d) if zoom || pointing.trackpad == Scrolling::Zooms => {
                let by = f64::from(f32::from(d.y)).clamp(-120., 120.);
                // Fingers and what they move go the same way, so there is nothing to reverse.
                let factor = Pointing {
                    reversed: false,
                    ..pointing
                }
                .zoom(by * 0.006);
                self.zoom_view(drawing, at, factor, false, cx);
            }
            ScrollDelta::Pixels(d) => self.pan_view(drawing, pixels(d), cx),
            ScrollDelta::Lines(d) if zoom || pointing.wheel == Scrolling::Zooms => {
                let by = f64::from(d.y).clamp(-4., 4.);
                self.zoom_view(drawing, at, pointing.zoom(by * 0.3), true, cx);
            }
            ScrollDelta::Lines(d) => {
                // Only macOS turns a wheel held with Shift sideways by itself.
                let by = match e.modifiers.shift && d.x == 0. {
                    true => [d.y, 0.],
                    false => [d.x, d.y],
                };
                self.pan_view(drawing, by.map(|lines| f64::from(lines) * DOTS_FOR_A_LINE), cx);
            }
        }
        self.drawing_hovered(drawing, e.position, e.modifiers, cx);
    }

    /// Moves one of the flat drawings.
    pub(crate) fn move_view(&self, drawing: DrawingId, cx: &mut Context<Self>, change: impl FnOnce(&mut Eye)) {
        match drawing {
            DrawingId::Sheet => self.update_sheet(cx, |b| change(&mut b.eye)),
            DrawingId::Board => self.update_board(cx, |b| change(&mut b.eye)),
            DrawingId::Solid => {}
        }
    }

    pub(super) fn pan_view(&self, drawing: DrawingId, by: [f64; 2], cx: &mut Context<Self>) {
        match drawing {
            DrawingId::Solid => self.update_board_3d(cx, |s| s.eye.pan(by)),
            _ => self.move_view(drawing, cx, |e| e.pan(by)),
        }
    }

    /// Zooms about a place on the canvas, in a step that glides or at once.
    fn zoom_view(&self, drawing: DrawingId, at: [f64; 2], factor: f64, step: bool, cx: &mut Context<Self>) {
        match drawing {
            DrawingId::Solid => self.update_board_3d(cx, |s| s.zoom_at(at, factor, step)),
            _ if step => self.move_view(drawing, cx, |e| e.notch(at, factor)),
            _ => self.move_view(drawing, cx, |e| e.zoom_at(at, factor)),
        }
    }

    /// Moves a view by the keyboard, or what is selected on it. True when the key was one of those that do.
    pub(crate) fn drawing_key(&mut self, drawing: DrawingId, chord: &str, cx: &mut Context<Self>) -> bool {
        if self.in_footprint() {
            return self.footprint_key(chord, cx);
        }
        if self.in_symbol() {
            return self.symbol_key(chord, cx);
        }
        let nudged = match drawing {
            DrawingId::Sheet => self.step_to_cell(chord, cx) || self.nudge_on_sheet(chord, cx),
            DrawingId::Board => self.nudge_key(chord, cx),
            DrawingId::Solid => false,
        };
        if nudged {
            return true;
        }
        let step = match chord {
            "Left" => [40., 0.],
            "Right" => [-40., 0.],
            "Up" => [0., 40.],
            "Down" => [0., -40.],
            "PageUp" | "PageDown" => {
                let by = if chord == "PageUp" { 1.25 } else { 0.8 };
                let at = self.pointer_on(drawing).unwrap_or(self.middle_of(drawing));
                self.zoom_view(drawing, at, by, true, cx);
                return true;
            }
            _ => return false,
        };
        self.pan_view(drawing, step, cx);
        true
    }

    /// Moves the place under the pointer to the middle of the view.
    pub(crate) fn centre_on_pointer(&self, cx: &mut Context<Self>) {
        let drawing = self.active_drawing();
        if let Some(at) = self.pointer_on(drawing) {
            let middle = self.middle_of(drawing);
            self.pan_view(drawing, [middle[0] - at[0], middle[1] - at[1]], cx);
        }
    }

    /// Where the pointer is on the canvas of a drawing, if it is over it.
    fn pointer_on(&self, drawing: DrawingId) -> Option<[f64; 2]> {
        let rect = self.sliding.drawn.panes[self.pane_of(drawing)];
        let at = self.canvas_position(drawing, self.pointer.position);
        let inside = |v: f64, size: f32| (0. ..=f64::from(size)).contains(&v);
        (inside(at[0], rect.w) && inside(at[1], rect.h)).then_some(at)
    }

    fn middle_of(&self, drawing: DrawingId) -> [f64; 2] {
        let rect = self.sliding.drawn.panes[self.pane_of(drawing)];
        [rect.w, rect.h].map(|v| f64::from(v) / 2.)
    }
}

pub(crate) fn pixels(p: gpui::Point<Pixels>) -> [f64; 2] {
    [p.x, p.y].map(|v| f64::from(f32::from(v)))
}

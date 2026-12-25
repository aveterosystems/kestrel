//! The footprint filling its pane, and what the pointer does there: clicks select, a drag moves what is selected or
//! draws a box, the other buttons and the wheel move the view, and the drawing tools take clicks on the grid.
//!
//! A press is the window's own drag of the board's drawing, so that it is followed anywhere in the window.

use ecad_edit::footprint::{Command, Item};
use ecad_model::{Point, Rect};
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, PinchEvent, Pixels, ScrollDelta, ScrollEvent, Styled, Window, div, px,
};

use crate::{
    drawings::{DrawingId, eye::Eye, pixels},
    editing::places::snapped,
    footprint_editor::picture::item_of,
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// The canvas of the footprint with everything the pointer does on it.
    pub(crate) fn footprint_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.footprint.open.as_deref() else {
            return div().into_any_element();
        };
        let look = self.footprint_look(editor, cx);
        let corners = self.pane_corners(1);
        editor.canvas.update(cx, |canvas, cx| {
            canvas.set_corners(corners);
            if !canvas.drawer().shows_look(&look) {
                canvas.change(cx).look_edited(&look);
            }
        });
        let failed = editor.on_card.borrow().failed().map(str::to_owned);
        let mut body = div()
            .id("footprint")
            .absolute()
            // Over the pane's own border, which is only seen when it has the focus.
            .inset(px(-2.))
            .cursor(if self.tool == "select" {
                CursorStyle::Arrow
            } else {
                CursorStyle::Crosshair
            })
            .child(editor.canvas.clone())
            .children(failed.map(|why| {
                let note = div().absolute().inset_0().flex().items_center().justify_center();
                note.text_color(self.theme.ink2).child(why)
            }));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            body = body.on_mouse_down(
                button,
                cx.listener(move |this, e, window, cx| this.footprint_pressed(button, e, window, cx)),
            );
        }
        body.on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.footprint_hovered(e.position, cx)))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.footprint_scrolled(e, cx)))
            .on_pinch(cx.listener(|this, e: &PinchEvent, _, cx| {
                let at = this.canvas_position(DrawingId::Board, e.position);
                this.move_footprint_view(cx, |eye| eye.zoom_at(at, f64::from(1. + e.delta).max(0.1)));
            }))
            .into_any_element()
    }

    /// Follows a drag that began on the footprint.
    pub(crate) fn footprint_dragged(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(Drag::Drawing {
            button,
            from,
            last,
            moved,
            add,
            ..
        }) = &mut self.drag
        else {
            return;
        };
        let (button, from, add) = (*button, *from, *add);
        let way = at - from;
        let began = !*moved && f32::from(way.x).hypot(f32::from(way.y)) > 4.;
        *moved |= began;
        if !*moved {
            return;
        }
        let by = pixels(at - *last);
        *last = at;
        if button != MouseButton::Left {
            return self.move_footprint_view(cx, |eye| eye.pan(by));
        }
        let place = self.footprint_place(at, cx);
        let grid = self.grid_step();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let Some(start) = editor.pressed_at else { return };
        if began {
            editor.carried = editor.picked_up(start, add, cx);
        }
        if let Some((_, moved_by)) = &mut editor.carried {
            *moved_by = snapped(place - start, grid);
            self.footprint_changed(cx);
        } else {
            // From right to left the box takes whatever it touches, as in Altium.
            editor.boxed = Some((Rect::around([start, place]), place.x < start.x));
            cx.notify();
        }
    }

    /// The end of a press on the footprint: a click selects, a drag puts down what it moved, and a box selects what
    /// is in it.
    pub(crate) fn footprint_released(&mut self, drag: Drag, window: &mut Window, cx: &mut Context<Self>) {
        let Drag::Drawing {
            button,
            from,
            moved,
            add,
            ..
        } = drag
        else {
            return;
        };
        let place = self.footprint_place(from, cx);
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let (carried, boxed) = (editor.carried.take(), editor.boxed.take());
        editor.pressed_at = None;
        if button == MouseButton::Right && !moved && self.tool == "select" {
            let [x, y] = pixels(from).map(|v| v as f32);
            return self.canvas_menu(x, y, window, cx);
        }
        if button != MouseButton::Left || self.tool != "select" {
            return cx.notify();
        }
        if let Some((items, by)) = carried {
            return self.edit_footprint_with(&Command::Move { items, by }, cx);
        }
        let found = match boxed {
            Some((area, touching)) => editor.things_in(area, touching, cx),
            None if !moved => editor.things_at(place, cx).into_iter().take(1).collect(),
            None => vec![],
        };
        editor.select(found, add);
        cx.notify();
    }

    /// Puts back what was being dragged.
    pub(crate) fn footprint_drag_cancelled(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.footprint.open.as_deref_mut() {
            (editor.carried, editor.boxed, editor.pressed_at) = (None, None, None);
        }
        self.footprint_changed(cx);
    }

    fn footprint_pressed(
        &mut self,
        button: MouseButton,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = self.footprint_place(e.position, cx);
        let on_grid = snapped(place, self.grid_step());
        let tool = self.tool;
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        editor.canvas.update(cx, |canvas, cx| canvas.change(cx).eye.halt());
        match (button, tool) {
            (MouseButton::Left, "select") => editor.pressed_at = Some(place),
            (MouseButton::Left, "measure") => {
                editor.measured = match editor.measured {
                    Some((a, None)) => Some((a, Some(on_grid))),
                    _ => Some((on_grid, None)),
                };
                return cx.notify();
            }
            (MouseButton::Left, _) => return self.footprint_tool_clicked(on_grid, e.click_count == 2, cx),
            // The right button takes back the last place clicked, then puts the tool away, as Esc does.
            (MouseButton::Right, _) if tool != "select" && !self.take_back_point(cx) => {
                return self.put_tool_away(cx);
            }
            (MouseButton::Right, _) if tool != "select" => return,
            _ => {}
        }
        self.panes_focus[1].focus(window, cx);
        self.drag = Some(Drag::Drawing {
            drawing: DrawingId::Board,
            button,
            from: e.position,
            last: e.position,
            moved: false,
            add: e.modifiers.shift,
            net: false,
        });
        cx.notify();
    }

    fn footprint_hovered(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        self.pointer.position = at;
        let place = self.footprint_place(at, cx);
        self.pointer.spot = Some((DrawingId::Board, place));
        let on_grid = snapped(place, self.grid_step());
        let select = self.tool == "select";
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        editor.pointer = Some(on_grid);
        editor.hovered = if select {
            editor.things_at(place, cx).first().copied()
        } else {
            None
        };
        cx.notify();
    }

    fn footprint_scrolled(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let at = self.canvas_position(DrawingId::Board, e.position);
        let zoom = e.modifiers.control || e.modifiers.platform;
        // A trackpad moves the drawing and a wheel zooms it, unless a key says otherwise, as on the board.
        match e.delta {
            ScrollDelta::Pixels(d) if !zoom => self.move_footprint_view(cx, |eye| eye.pan(pixels(d))),
            ScrollDelta::Pixels(d) => {
                let by = f64::from(f32::from(d.y)).clamp(-120., 120.);
                self.move_footprint_view(cx, |eye| eye.zoom_at(at, (by * 0.006).exp()));
            }
            ScrollDelta::Lines(d) => {
                let by = f64::from(d.y).clamp(-4., 4.);
                self.move_footprint_view(cx, |eye| eye.notch(at, (by * 0.3).exp()));
            }
        }
    }

    /// Moves the view of the footprint.
    pub(crate) fn move_footprint_view(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Eye)) {
        if let Some(editor) = self.footprint.open.as_deref() {
            editor
                .canvas
                .update(cx, |canvas, cx| change(&mut canvas.change(cx).eye));
        }
    }

    /// Where on the footprint a place in the window is.
    fn footprint_place(&self, at: gpui::Point<Pixels>, cx: &Context<Self>) -> Point {
        let at = self.canvas_position(DrawingId::Board, at);
        self.footprint
            .open
            .as_deref()
            .map_or(Point::ZERO, |e| e.canvas.read(cx).drawer().eye.place(at))
    }
}

impl super::FootprintEditor {
    /// What a drag from `at` takes along: what is selected if it starts on that, or else what it starts on.
    fn picked_up(&mut self, at: Point, add: bool, cx: &Context<Workspace>) -> Option<(Vec<Item>, Point)> {
        let under = self.things_at(at, cx);
        if under.iter().any(|item| self.selection.contains(item)) {
            return Some((self.selection.clone(), Point::ZERO));
        }
        let first = *under.first()?;
        self.select(vec![first], add);
        Some((self.selection.clone(), Point::ZERO))
    }

    fn things_at(&self, at: Point, cx: &Context<Workspace>) -> Vec<Item> {
        let drawer = self.canvas.read(cx).drawer();
        drawer.things_at(at).into_iter().filter_map(item_of).collect()
    }

    fn things_in(&self, area: Rect, touching: bool, cx: &Context<Workspace>) -> Vec<Item> {
        let drawer = self.canvas.read(cx).drawer();
        drawer
            .things_in(area, touching)
            .into_iter()
            .filter_map(item_of)
            .collect()
    }

    /// Selects things, or with Shift adds those that are not selected and takes away those that are.
    pub(super) fn select(&mut self, found: Vec<Item>, add: bool) {
        if !add {
            self.selection = found;
            return;
        }
        for item in found {
            match self.selection.iter().position(|i| *i == item) {
                Some(at) => _ = self.selection.remove(at),
                None => self.selection.push(item),
            }
        }
    }
}

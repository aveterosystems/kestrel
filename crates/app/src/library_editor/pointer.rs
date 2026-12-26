//! What the pointer does on the drawing of a library editor: clicks select, a drag moves what is selected or draws a
//! box, the other buttons and the wheel move the view, and the drawing tools take clicks on the grid.
//!
//! A press is the window's own drag of the drawing in the middle pane, so that it is followed anywhere in the window.
//! Each editor says through `PartEditor` what its drawing holds and what a change to it means.

use ecad_model::{Point, Rect};
use gpui::{
    App, Context, CursorStyle, InteractiveElement, MouseButton, MouseDownEvent, MouseMoveEvent, PinchEvent, Pixels,
    ScrollDelta, ScrollEvent, Stateful, Styled, Window, div, px,
};

use crate::{
    drawings::{DrawingId, eye::Eye, pixels},
    editing::places::snapped,
    workspace::{Drag, Workspace},
};

/// Where the pointer is on an editor's drawing, and what a press there is doing.
pub(crate) struct Pointing<I> {
    pub hovered: Option<I>,
    /// Where the pointer is, on the grid.
    pub pointer: Option<Point>,
    /// The start of a measurement, and its end once that is placed.
    pub measured: Option<(Point, Option<Point>)>,
    /// Where the left button went down, a box being drawn and whether it takes what it touches, and what a drag
    /// carries and how far.
    pub pressed_at: Option<Point>,
    pub boxed: Option<(Rect, bool)>,
    pub carried: Option<(Vec<I>, Point)>,
}

impl<I> Default for Pointing<I> {
    fn default() -> Self {
        Self {
            hovered: None,
            pointer: None,
            measured: None,
            pressed_at: None,
            boxed: None,
            carried: None,
        }
    }
}

/// What the pointer needs to know of an editor of a library part.
pub(crate) trait PartEditor: Sized + 'static {
    /// One thing in the part that can be selected.
    type Item: Copy + PartialEq;
    /// The editor of this kind that is open, if one is.
    fn open(workspace: &Workspace) -> Option<&Self>;
    /// The same, to change.
    fn open_mut(workspace: &mut Workspace) -> Option<&mut Self>;
    /// Where the pointer is on its drawing.
    fn pointing(&mut self) -> &mut Pointing<Self::Item>;
    /// What is selected.
    fn selection(&mut self) -> &mut Vec<Self::Item>;
    /// What is under a place, the top first.
    fn things_at(&self, at: Point, cx: &App) -> Vec<Self::Item>;
    /// What is in an area, or with `touching` what touches it.
    fn things_in(&self, area: Rect, touching: bool, cx: &App) -> Vec<Self::Item>;
    /// Where on the part a place on the canvas is.
    fn place(&self, at: [f64; 2], cx: &App) -> Point;
    /// Moves the view of the part.
    fn move_eye(&self, cx: &mut App, change: impl FnOnce(&mut Eye));
    /// The grid that clicks and moves keep to.
    fn grid(workspace: &Workspace) -> i64;
    /// Moves things by a step that can be undone.
    fn moved(workspace: &mut Workspace, items: Vec<Self::Item>, by: Point, cx: &mut Context<Workspace>);
    /// Draws again after what is carried moved.
    fn changed(workspace: &mut Workspace, cx: &mut Context<Workspace>);
    /// A click of the drawing tool in hand.
    fn tool_clicked(workspace: &mut Workspace, at: Point, twice: bool, cx: &mut Context<Workspace>);
    /// Takes back the last place the tool clicked. False when there was none.
    fn take_back_point(workspace: &mut Workspace, cx: &mut Context<Workspace>) -> bool;
}

impl Workspace {
    /// The area of an editor's canvas, with everything the pointer does on it.
    pub(crate) fn part_view<E: PartEditor>(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let mut body = div()
            .id(id)
            .absolute()
            // Over the pane's own border, which is only seen when it has the focus.
            .inset(px(-2.))
            .cursor(if self.tool == "select" {
                CursorStyle::Arrow
            } else {
                CursorStyle::Crosshair
            });
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            body = body.on_mouse_down(
                button,
                cx.listener(move |this, e, window, cx| this.part_pressed::<E>(button, e, window, cx)),
            );
        }
        body.on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.part_hovered::<E>(e.position, cx)))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.part_scrolled::<E>(e, cx)))
            .on_pinch(cx.listener(|this, e: &PinchEvent, _, cx| {
                let at = this.canvas_position(DrawingId::Board, e.position);
                this.move_part_view::<E>(cx, |eye| eye.zoom_at(at, f64::from(1. + e.delta).max(0.1)));
            }))
    }

    /// Follows a drag that began on the part.
    pub(crate) fn part_dragged<E: PartEditor>(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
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
            return self.move_part_view::<E>(cx, |eye| eye.pan(by));
        }
        let place = self.part_place::<E>(at, cx);
        let grid = E::grid(self);
        let Some(editor) = E::open_mut(self) else { return };
        let Some(start) = editor.pointing().pressed_at else {
            return;
        };
        if began {
            editor.pointing().carried = picked_up(editor, start, add, cx);
        }
        if let Some((_, moved_by)) = &mut editor.pointing().carried {
            *moved_by = snapped(place - start, grid);
            E::changed(self, cx);
        } else {
            // From right to left the box takes whatever it touches, as in Altium.
            editor.pointing().boxed = Some((Rect::around([start, place]), place.x < start.x));
            cx.notify();
        }
    }

    /// The end of a press on the part: a click selects, a drag puts down what it moved, and a box selects what is
    /// in it.
    pub(crate) fn part_released<E: PartEditor>(&mut self, drag: Drag, window: &mut Window, cx: &mut Context<Self>) {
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
        let place = self.part_place::<E>(from, cx);
        let select = self.tool == "select";
        let Some(editor) = E::open_mut(self) else { return };
        let pointing = editor.pointing();
        let (carried, boxed) = (pointing.carried.take(), pointing.boxed.take());
        pointing.pressed_at = None;
        if button == MouseButton::Right && !moved && select {
            let [x, y] = pixels(from).map(|v| v as f32);
            return self.canvas_menu(x, y, window, cx);
        }
        if button != MouseButton::Left || !select {
            return cx.notify();
        }
        if let Some((items, by)) = carried {
            return E::moved(self, items, by, cx);
        }
        let found = match boxed {
            Some((area, touching)) => editor.things_in(area, touching, cx),
            None if !moved => editor.things_at(place, cx).into_iter().take(1).collect(),
            None => vec![],
        };
        super::select(editor.selection(), found, add);
        cx.notify();
    }

    /// Puts back what was being dragged.
    pub(crate) fn part_drag_cancelled<E: PartEditor>(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = E::open_mut(self) {
            let pointing = editor.pointing();
            (pointing.carried, pointing.boxed, pointing.pressed_at) = (None, None, None);
        }
        E::changed(self, cx);
    }

    /// Moves the view of the part.
    pub(crate) fn move_part_view<E: PartEditor>(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Eye)) {
        if let Some(editor) = E::open(self) {
            editor.move_eye(cx, change);
        }
    }

    fn part_pressed<E: PartEditor>(
        &mut self,
        button: MouseButton,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = self.part_place::<E>(e.position, cx);
        let on_grid = snapped(place, E::grid(self));
        let tool = self.tool;
        let Some(editor) = E::open_mut(self) else { return };
        editor.move_eye(cx, Eye::halt);
        let pointing = editor.pointing();
        match (button, tool) {
            (MouseButton::Left, "select") => pointing.pressed_at = Some(place),
            (MouseButton::Left, "measure") => {
                pointing.measured = match pointing.measured {
                    Some((a, None)) => Some((a, Some(on_grid))),
                    _ => Some((on_grid, None)),
                };
                return cx.notify();
            }
            (MouseButton::Left, _) => return E::tool_clicked(self, on_grid, e.click_count == 2, cx),
            // The right button takes back the last place clicked, then puts the tool away, as Esc does.
            (MouseButton::Right, _) if tool != "select" && !E::take_back_point(self, cx) => {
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

    fn part_hovered<E: PartEditor>(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        self.pointer.position = at;
        let place = self.part_place::<E>(at, cx);
        self.pointer.spot = Some((DrawingId::Board, place));
        let on_grid = snapped(place, E::grid(self));
        let select = self.tool == "select";
        let Some(editor) = E::open_mut(self) else { return };
        let hovered = if select {
            editor.things_at(place, cx).first().copied()
        } else {
            None
        };
        let pointing = editor.pointing();
        (pointing.pointer, pointing.hovered) = (Some(on_grid), hovered);
        cx.notify();
    }

    fn part_scrolled<E: PartEditor>(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let at = self.canvas_position(DrawingId::Board, e.position);
        let zoom = e.modifiers.control || e.modifiers.platform;
        // A trackpad moves the drawing and a wheel zooms it, unless a key says otherwise, as on the board.
        match e.delta {
            ScrollDelta::Pixels(d) if !zoom => self.move_part_view::<E>(cx, |eye| eye.pan(pixels(d))),
            ScrollDelta::Pixels(d) => {
                let by = f64::from(f32::from(d.y)).clamp(-120., 120.);
                self.move_part_view::<E>(cx, |eye| eye.zoom_at(at, (by * 0.006).exp()));
            }
            ScrollDelta::Lines(d) => {
                let by = f64::from(d.y).clamp(-4., 4.);
                self.move_part_view::<E>(cx, |eye| eye.notch(at, (by * 0.3).exp()));
            }
        }
    }

    /// Where on the part a place in the window is.
    fn part_place<E: PartEditor>(&self, at: gpui::Point<Pixels>, cx: &App) -> Point {
        let at = self.canvas_position(DrawingId::Board, at);
        E::open(self).map_or(Point::ZERO, |editor| editor.place(at, cx))
    }
}

/// What a drag from `at` takes along: what is selected if it starts on that, or else what it starts on.
fn picked_up<E: PartEditor>(editor: &mut E, at: Point, add: bool, cx: &App) -> Option<(Vec<E::Item>, Point)> {
    let under = editor.things_at(at, cx);
    if !under.iter().any(|item| editor.selection().contains(item)) {
        super::select(editor.selection(), vec![*under.first()?], add);
    }
    Some((editor.selection().clone(), Point::ZERO))
}

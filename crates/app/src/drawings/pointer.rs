//! Following the pointer over a drawing: what is under it, clicks, and boxes drawn round things.

use ecad_model::{Point, Rect};
use gpui::{
    App, Context, Div, FontWeight, IntoElement, Modifiers, MouseButton, ParentElement, Pixels, Styled, Window,
    anchored, div, point, prelude::*, px,
};

use crate::{
    drawings::{DrawingId, Thing, board::pointer::owner, movement::pixels},
    widgets::{NOTE, floating},
    workspace::{Drag, Selection, View, Workspace},
};

/// What the pointer is over, for the note beside it.
pub(crate) struct UnderPointer {
    pub name: String,
    pub about: String,
}

/// Where the pointer is, and what it did last.
#[derive(Default)]
pub(crate) struct Pointer {
    /// What it is over on a drawing, where on which drawing that is, and where in the window.
    pub over: Option<Thing>,
    pub spot: Option<(DrawingId, Point)>,
    pub position: gpui::Point<Pixels>,
    /// Where a selection being made was clicked, which its net lights up from.
    pub clicked: Option<(DrawingId, Point)>,
    /// Where the last click was, which the status bar measures from.
    pub last_click: Option<(DrawingId, Point)>,
    /// The start of a measurement, and its end once that is placed.
    pub measured: Option<(Point, Option<Point>)>,
}

impl Pointer {
    /// Drops every place on the last design. Where it is in the window stays true.
    pub(crate) fn forget_design(&mut self) {
        *self = Self {
            position: self.position,
            ..Self::default()
        };
    }
}

impl Workspace {
    pub(super) fn drawing_hovered(
        &mut self,
        drawing: DrawingId,
        at: gpui::Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        if self.drag.is_some() {
            return;
        }
        let place = self.drawing_position(drawing, at, cx);
        self.pointer.spot = place.map(|p| (drawing, p));
        self.pointer.position = at;
        if self.drafting.carried.is_some() {
            if let (DrawingId::Sheet, Some(place)) = (drawing, place) {
                self.carry_over_sheet(place, modifiers, cx);
            }
            return cx.notify();
        }
        if self.editing.carried.is_some() {
            if let (DrawingId::Board, Some(place)) = (drawing, place) {
                self.carry_to(place, modifiers, cx);
            }
            return;
        }
        if let (DrawingId::Sheet, Some(place), true) = (drawing, place, self.draws_on_sheet()) {
            self.tool_hovered(place, cx);
            return cx.notify();
        }
        if drawing == DrawingId::Board && (self.lays_copper() || self.drags_until_click()) {
            place.into_iter().for_each(|place| self.drag_to_place(place, cx));
        }
        if drawing == DrawingId::Board && self.draws_outline() {
            self.pointer.over = None;
            return cx.notify();
        }
        let is_outlined = matches!(self.tool, "select" | "route" | "multi" | "probe") && !self.routing.is_under_way();
        self.pointer.over = match (drawing, place) {
            _ if !is_outlined => None,
            (DrawingId::Sheet, Some(place)) if self.probes() => self.probe_hovered(place, cx).map(Thing::Sheet),
            (DrawingId::Sheet, Some(place)) => self.sheet_thing(place, cx).map(Thing::Sheet),
            (DrawingId::Board, Some(place)) if self.tool != "select" => {
                self.copper_to_start_on(place, cx).map(Thing::Board)
            }
            _ => self.board_thing_under(drawing, at, cx).map(Thing::Board),
        };
        cx.notify();
    }

    /// Follows a press on a drawing. The left button moves what is under it or draws a box, and the others drag the
    /// view. In 3D the left one turns the board, and so does the right one with Shift.
    pub(crate) fn drawing_dragged(&mut self, at: gpui::Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        if self.library_dragged(at, cx) {
            return;
        }
        let Some(Drag::Drawing {
            drawing,
            button,
            from,
            last,
            moved,
            add: shift,
            ..
        }) = &mut self.drag
        else {
            return;
        };
        let (drawing, button, shift) = (*drawing, *button, *shift);
        let way = at - *from;
        let from = *from;
        let began = !*moved && f32::from(way.x).hypot(f32::from(way.y)) > 4.;
        *moved |= began;
        if !*moved {
            return;
        }
        let by = at - *last;
        *last = at;
        let place = self.drawing_position(drawing, at, cx);
        if drawing != DrawingId::Solid && button == MouseButton::Left {
            if let Some(place) = place.filter(|_| drawing == DrawingId::Board && self.lays_copper()) {
                self.pointer.spot = Some((drawing, place));
                self.pointer.position = at;
                return self.follow_pointer(place, cx);
            }
            if let Some(place) = place.filter(|_| drawing == DrawingId::Board && self.outlines.is_dragging()) {
                self.pointer.spot = Some((drawing, place));
                self.pointer.position = at;
                return self.drag_grip_to(place, cx);
            }
            if let Some(place) = place.filter(|_| drawing == DrawingId::Sheet && self.sheet_shapes.is_dragging()) {
                self.pointer.spot = Some((drawing, place));
                self.pointer.position = at;
                return self.drag_sheet_grip_to(place, cx);
            }
            if began && self.tool == "select" && self.picked_up(drawing, from, modifiers, cx) {
                // A thing that is locked cannot be dragged, and no box is meant by that either.
                self.drag = self.drag.take().filter(|_| self.is_held());
            }
            if let Some(place) = place.filter(|_| self.is_held()) {
                self.pointer.spot = Some((drawing, place));
                self.pointer.position = at;
                return match drawing {
                    DrawingId::Sheet => self.carry_over_sheet(place, modifiers, cx),
                    _ => self.carry_to(place, modifiers, cx),
                };
            }
            // Option on a thing keeps its drag level, and on nothing draws a lasso instead of a box.
            if let Some(place) = place.filter(|_| drawing == DrawingId::Board && self.drag.is_some()) {
                let start = self.drawing_position(drawing, from, cx);
                if self.lasso_dragged(began && modifiers.alt, start, place, cx) {
                    return;
                }
            }
        }
        self.pointer.over = None;
        if drawing == DrawingId::Solid && (button == MouseButton::Left || shift) {
            self.update_board_3d(cx, |s| s.eye.turn(pixels(by)));
        } else if button != MouseButton::Left {
            self.pan_view(drawing, pixels(by), cx);
        }
        self.pointer.spot = place.map(|p| (drawing, p));
        cx.notify();
    }

    /// Takes up what was pressed on a drawing. The view may have moved since, but only by what is on screen now.
    fn picked_up(
        &mut self,
        drawing: DrawingId,
        from: gpui::Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(from) = self.drawing_position(drawing, from, cx) else {
            return false;
        };
        match drawing {
            DrawingId::Sheet => self.pick_up_on_sheet(from, modifiers, cx),
            _ => self.pick_up(from, modifiers, cx),
        }
    }

    /// The end of a press on a drawing: a click, a menu, a box, or nothing after the view was dragged.
    pub(crate) fn drawing_released(&mut self, drag: Drag, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.library_released(drag, window, cx) else {
            return;
        };
        let Drag::Drawing {
            drawing,
            button,
            from,
            last,
            moved,
            add,
            net,
        } = drag
        else {
            return;
        };
        if drawing == DrawingId::Solid && moved {
            return;
        }
        if self.outlines.is_dragging() {
            return match moved {
                true => self.land_grip(cx),
                false => self.outlines.end_drag(),
            };
        }
        if self.sheet_shapes.is_dragging() {
            return match moved {
                true => self.land_sheet_grip(cx),
                false => self.sheet_shapes.end_drag(),
            };
        }
        if drawing == DrawingId::Board && button == MouseButton::Left && self.lays_copper() {
            if let Some(at) = self.drawing_position(drawing, last, cx) {
                match self
                    .drawing_position(drawing, from, cx)
                    .filter(|_| moved && self.picks_pads())
                {
                    Some(corner) => self.box_for_bus(Rect::around([corner, at]), at, cx),
                    None => self.click_to_lay(at, net, cx),
                }
            }
            return;
        }
        let at = self.drawing_position(drawing, from, cx);
        match (button, moved, at) {
            (MouseButton::Left, false, _) if self.view == View::Simulate => {
                let thing = self.board_thing_under(drawing, from, cx);
                self.results_click(thing, cx);
            }
            // There is nothing to select or change on results.
            (MouseButton::Left | MouseButton::Right, ..) if self.view == View::Simulate => {}
            (MouseButton::Left, false, Some(at)) if drawing == DrawingId::Sheet && self.probes() => {
                self.probe_click(at, cx);
            }
            (MouseButton::Left, false, None) if !add => self.select(Selection::Nothing, false, cx),
            (MouseButton::Left, false, Some(at)) => match drawing {
                DrawingId::Sheet => self.sheet_click(at, add, net, cx),
                DrawingId::Board | DrawingId::Solid => {
                    let thing = self.board_thing_under(drawing, from, cx);
                    self.board_click(at, thing, add, net, cx);
                }
            },
            (MouseButton::Left, true, Some(_)) if self.lasso_released(add, cx) => {}
            (MouseButton::Left, true, Some(at)) if self.tool == "select" => {
                if let Some(end) = self.drawing_position(drawing, last, cx) {
                    self.select_in_box(drawing, Rect::around([at, end]), last.x < from.x, add, cx);
                }
            }
            (MouseButton::Right, false, at) => self.right_click(drawing, from, at, net, window, cx),
            _ => {}
        }
    }

    /// Selects what is in a box, or with `touching` also what it only touches.
    fn select_in_box(&mut self, drawing: DrawingId, area: Rect, touching: bool, add: bool, cx: &mut Context<Self>) {
        let found = match drawing {
            DrawingId::Sheet => self.sheet_box(area, touching, cx),
            DrawingId::Board | DrawingId::Solid => self.board_box(area, touching, cx),
        };
        self.select_found(drawing, found, area.min, add, cx);
    }

    /// Selects what a box or lasso found, or with `add` adds it to what is selected.
    pub(crate) fn select_found(
        &mut self,
        drawing: DrawingId,
        found: Selection,
        at: Point,
        add: bool,
        cx: &mut Context<Self>,
    ) {
        if add && found == Selection::Nothing {
            return;
        }
        let found = if add && self.selection != Selection::Nothing {
            self.selection.merged(found)
        } else {
            found
        };
        self.pointer.clicked = Some((drawing, at));
        self.select(found, false, cx);
    }

    /// Puts the tool in hand away, or selects what is there and opens its menu.
    fn right_click(
        &mut self,
        drawing: DrawingId,
        from: gpui::Point<Pixels>,
        at: Option<Point>,
        net: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.step_out(cx) {
            return;
        }
        if self.tool != "select" {
            // Once ends what was begun, and once more puts the tool itself away.
            if !self.end_drawing(true, cx) && !self.right_click_outline(cx) {
                self.put_tool_away(cx);
            }
            return;
        }
        let found = match (drawing, at) {
            // A corner of the selected outline keeps it selected, so the menu can take that corner away.
            (DrawingId::Board, Some(at)) if self.is_on_grip(at, cx) => Selection::Nothing,
            (DrawingId::Sheet, Some(at)) if self.is_on_sheet_grip(at, cx) => Selection::Nothing,
            (DrawingId::Sheet, Some(at)) => self.sheet_meant(at, net, cx),
            _ => self.board_meant(self.board_thing_under(drawing, from, cx), net),
        };
        if found != Selection::Nothing && !self.selection.holds(&found) {
            // The board in 3D is the same board, so its places count for both.
            let drawing = if drawing == DrawingId::Solid {
                DrawingId::Board
            } else {
                drawing
            };
            self.pointer.clicked = at.map(|at| (drawing, at));
            self.select(found, false, cx);
        }
        self.canvas_menu(from.x.into(), from.y.into(), window, cx);
    }

    /// The likeliest thing on the board at a place in the window.
    fn board_thing_under(&self, drawing: DrawingId, at: gpui::Point<Pixels>, cx: &App) -> Option<ecad_render::Item> {
        match drawing {
            DrawingId::Solid => {
                let hit = self
                    .board_3d
                    .canvas
                    .read(cx)
                    .drawer()
                    .hit(self.canvas_position(drawing, at))?;
                hit.0.map(owner).filter(|i| self.filter_allows(*i))
            }
            _ => self.board_thing_at(self.drawing_position(drawing, at, cx)?, cx),
        }
    }

    pub(super) fn under_pointer(&self, cx: &App) -> Option<UnderPointer> {
        if self.view == View::Simulate {
            return self.results_note(cx);
        }
        match self.pointer.over {
            Some(Thing::Sheet(i)) if self.probes() => self.probe_note(i),
            Some(Thing::Sheet(i)) => self.describe_on_sheet(i),
            Some(Thing::Board(i)) => self.describe_on_board(i),
            None => self.measured_note(),
        }
    }

    pub(super) fn pointer_note(&self, n: UnderPointer) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let body: Div = floating(theme, NOTE)
            .px(px(9.))
            .py(px(5.))
            .whitespace_nowrap()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(n.name))
            .when(!n.about.is_empty(), |s| {
                s.child(div().text_color(theme.ink2).child(n.about))
            });
        gpui::deferred(
            anchored()
                .position(self.pointer.position)
                .offset(point(px(16.), px(18.)))
                .snap_to_window_with_margin(px(6.))
                .child(body),
        )
    }

    /// The box being drawn on this drawing, and whether it takes what it only touches.
    pub(crate) fn drag_box(&self, drawing: DrawingId, cx: &App) -> Option<(Rect, bool)> {
        match &self.drag {
            Some(Drag::Drawing {
                drawing: here,
                from,
                last,
                moved: true,
                button: MouseButton::Left,
                ..
            }) if *here == drawing
                && !self.is_held()
                && (!self.lays_copper() || self.picks_pads())
                && !self.outlines.takes_drag()
                && !self.sheet_shapes.is_dragging() =>
            {
                let area = Rect::around([
                    self.drawing_position(drawing, *from, cx)?,
                    self.drawing_position(drawing, *last, cx)?,
                ]);
                // Pads are picked by their middles, whichever way the box is drawn.
                Some((area, last.x < from.x && !self.picks_pads()))
            }
            _ => None,
        }
    }

    /// Where a place in the window is on a drawing's canvas.
    pub(crate) fn canvas_position(&self, drawing: DrawingId, at: gpui::Point<Pixels>) -> [f64; 2] {
        let rect = self.sliding.drawn.panes[self.pane_of(drawing)];
        let [x, y] = pixels(at);
        [x - f64::from(rect.x), y - f64::from(rect.y)]
    }

    /// Where on the drawing that is. In 3D there may be nothing there.
    pub(super) fn drawing_position(&self, drawing: DrawingId, at: gpui::Point<Pixels>, cx: &App) -> Option<Point> {
        let at = self.canvas_position(drawing, at);
        match self.eye_of(drawing, cx) {
            Some(eye) => Some(eye.place(at)),
            None => self.board_3d.canvas.read(cx).drawer().hit(at).map(|h| h.1),
        }
    }
}

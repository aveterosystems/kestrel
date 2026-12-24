//! Following the pointer over a drawing: what is under it, clicks, and boxes drawn round things.

use ecad_model::{Point, Rect};
use gpui::{
    App, Context, Div, FontWeight, IntoElement, MouseButton, ParentElement, Pixels, Styled, Window, anchored, div,
    point, prelude::*, px,
};

use crate::{
    drawings::{DrawingId, Thing, board::pointer::owner, movement::pixels},
    workspace::{Drag, Selection, View, Workspace},
};

/// What the pointer is over, for the note beside it.
pub struct UnderPointer {
    pub name: String,
    pub about: String,
}

/// Where the pointer is, and what it did last.
#[derive(Default)]
pub struct Pointer {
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
    pub fn forget_design(&mut self) {
        *self = Self {
            position: self.position,
            ..Self::default()
        };
    }
}

impl Workspace {
    pub(super) fn drawing_hovered(&mut self, on: DrawingId, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        let place = self.drawing_position(on, at, cx);
        self.pointer.spot = place.map(|p| (on, p));
        self.pointer.position = at;
        self.pointer.over = match (on, place) {
            (DrawingId::Sheet, Some(place)) => self.sheet_thing(place, cx).map(Thing::Sheet),
            _ => self.board_thing_under(on, at, cx).map(Thing::Board),
        }
        .filter(|_| self.tool == "select");
        cx.notify();
    }

    /// Follows a press on a drawing. The left button draws a box and the others drag the view. In 3D the left one
    /// turns the board, and so does the right one with Shift.
    pub fn drawing_dragged(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(Drag::Drawing {
            on,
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
        let (on, button, shift) = (*on, *button, *shift);
        let way = at - *from;
        *moved |= f32::from(way.x).hypot(f32::from(way.y)) > 4.;
        if !*moved {
            return;
        }
        let by = at - *last;
        *last = at;
        self.pointer.over = None;
        if on == DrawingId::Solid && (button == MouseButton::Left || shift) {
            self.update_board_3d(cx, |s| s.eye.turn(pixels(by)));
        } else if button != MouseButton::Left {
            self.pan_view(on, pixels(by), cx);
        }
        self.pointer.spot = self.drawing_position(on, at, cx).map(|p| (on, p));
        cx.notify();
    }

    /// The end of a press on a drawing: a click, a menu, a box, or nothing after the view was dragged.
    pub fn drawing_released(&mut self, drag: Drag, window: &mut Window, cx: &mut Context<Self>) {
        let Drag::Drawing {
            on,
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
        if on == DrawingId::Solid && moved {
            return;
        }
        let at = self.drawing_position(on, from, cx);
        match (button, moved, at) {
            (MouseButton::Left, false, _) if self.view == View::Simulate => {
                let thing = self.board_thing_under(on, from, cx);
                self.results_click(thing, cx);
            }
            // There is nothing to select or change on results.
            (MouseButton::Left | MouseButton::Right, ..) if self.view == View::Simulate => {}
            (MouseButton::Left, false, None) if !add => self.select(Selection::Nothing, false, cx),
            (MouseButton::Left, false, Some(at)) => match on {
                DrawingId::Sheet => self.sheet_click(at, add, net, cx),
                DrawingId::Board | DrawingId::Solid => {
                    let thing = self.board_thing_under(on, from, cx);
                    self.board_click(at, thing, add, net, cx);
                }
            },
            (MouseButton::Left, true, Some(at)) if self.tool == "select" => {
                let Some(end) = self.drawing_position(on, last, cx) else {
                    return;
                };
                let area = Rect::around([at, end]);
                let touching = last.x < from.x;
                let pick = match on {
                    DrawingId::Sheet => self.sheet_box(area, touching, cx),
                    DrawingId::Board | DrawingId::Solid => self.board_box(area, touching, cx),
                };
                if add && pick == Selection::Nothing {
                    return;
                }
                let pick = if add && self.selection != Selection::Nothing {
                    self.selection.merged(pick)
                } else {
                    pick
                };
                self.pointer.clicked = Some((on, area.min));
                self.select(pick, false, cx);
            }
            (MouseButton::Right, false, at) => {
                if self.tool != "select" {
                    self.put_tool_away(cx);
                    return;
                }
                let pick = match (on, at) {
                    (DrawingId::Sheet, Some(at)) => self.sheet_meant(at, net, cx),
                    _ => self.board_meant(self.board_thing_under(on, from, cx), net),
                };
                if pick != Selection::Nothing && !self.selection.holds(&pick) {
                    // The board in 3D is the same board, so its places count for both.
                    self.pointer.clicked =
                        at.map(|at| (if on == DrawingId::Solid { DrawingId::Board } else { on }, at));
                    self.select(pick, false, cx);
                }
                self.canvas_menu(from.x.into(), from.y.into(), window, cx);
            }
            _ => {}
        }
    }

    /// The likeliest thing on the board at a place in the window.
    fn board_thing_under(&self, on: DrawingId, at: gpui::Point<Pixels>, cx: &App) -> Option<ecad_render::Item> {
        match on {
            DrawingId::Solid => {
                let hit = self
                    .board_3d
                    .canvas
                    .read(cx)
                    .drawer()
                    .hit(self.canvas_position(on, at))?;
                hit.0.map(owner).filter(|i| self.filter_allows(*i))
            }
            _ => self.board_thing_at(self.drawing_position(on, at, cx)?, cx),
        }
    }

    pub(super) fn under_pointer(&self) -> Option<UnderPointer> {
        if self.view == View::Simulate {
            return self.results_note();
        }
        match self.pointer.over {
            Some(Thing::Sheet(i)) => self.describe_on_sheet(i),
            Some(Thing::Board(i)) => self.describe_on_board(i),
            None => self.measured_note(),
        }
    }

    pub(super) fn pointer_note(&self, n: UnderPointer) -> impl IntoElement + use<> {
        let t = &self.theme;
        let body: Div = div()
            .px(px(9.))
            .py(px(5.))
            .rounded(px(8.))
            .bg(t.float)
            .shadow(t.lift())
            .whitespace_nowrap()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(n.name))
            .when(!n.about.is_empty(), |s| {
                s.child(div().text_color(t.ink2).child(n.about))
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
    pub fn drag_box(&self, on: DrawingId, cx: &App) -> Option<(Rect, bool)> {
        match &self.drag {
            Some(Drag::Drawing {
                on: here,
                from,
                last,
                moved: true,
                button: MouseButton::Left,
                ..
            }) if *here == on => {
                let area = Rect::around([
                    self.drawing_position(on, *from, cx)?,
                    self.drawing_position(on, *last, cx)?,
                ]);
                Some((area, last.x < from.x))
            }
            _ => None,
        }
    }

    /// Where a place in the window is on a drawing's canvas.
    pub fn canvas_position(&self, on: DrawingId, at: gpui::Point<Pixels>) -> [f64; 2] {
        let r = self.sliding.drawn.panes[self.pane_of(on)];
        let [x, y] = pixels(at);
        [x - f64::from(r.x), y - f64::from(r.y)]
    }

    /// Where on the drawing that is. In 3D there may be nothing there.
    pub fn drawing_position(&self, on: DrawingId, at: gpui::Point<Pixels>, cx: &App) -> Option<Point> {
        let at = self.canvas_position(on, at);
        match self.eye_of(on, cx) {
            Some(eye) => Some(eye.place(at)),
            None => self.board_3d.canvas.read(cx).drawer().hit(at).map(|h| h.1),
        }
    }
}

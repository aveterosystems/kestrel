//! The three drawings of a part, with the pins that are pointed at lit in all of them.

use std::sync::Arc;

use ecad_canvas::Canvas;
use ecad_model::Board;
use ecad_render::{Scene, three::Library};
use gpui::{AppContext, Context, Corners, Entity, Pixels, Point, ScrollDelta, ScrollEvent, px};

use crate::{
    drawings::{
        board::{self, BoardDraw, SharedBoardOnCard},
        board_3d::Board3dDraw,
        pixels,
        schematic::{self, SheetDraw},
    },
    layout::Rect,
    parts::chosen::Part,
    workspace::Workspace,
};

/// One of the three drawings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drawing {
    Symbol,
    Footprint,
    Model,
}

/// The drawings, which are in the window or in the panel, and never in both.
pub(super) struct Stage {
    pub symbol: Entity<Canvas<SheetDraw>>,
    pub footprint: Entity<Canvas<BoardDraw>>,
    pub model: Entity<Canvas<Board3dDraw>>,
    /// The drawing that is dragged, and where the pointer was last. The model turns, and the others move.
    dragged: Option<(Drawing, Point<Pixels>)>,
}

impl Stage {
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        let empty = Arc::new(Scene::build(&Board::default()));
        let on_card = SharedBoardOnCard::default();
        let model = Board3dDraw::new(empty.clone(), Library::default(), on_card.clone());
        Self {
            symbol: schematic::canvas(None, cx),
            footprint: board::canvas(empty, on_card, cx),
            model: cx.new(|_| Canvas::new(model)),
            dragged: None,
        }
    }

    /// Goes over to another part.
    pub fn show(&mut self, part: &Part, library: &Library, cx: &mut Context<Workspace>) {
        self.dragged = None;
        self.symbol
            .update(cx, |canvas, cx| canvas.change(cx).show_alone(part.sheet.clone()));
        self.footprint
            .update(cx, |canvas, cx| canvas.change(cx).show_alone(part.board.clone()));
        self.model.update(cx, |canvas, cx| {
            canvas.change(cx).show_alone(part.board.clone(), library.clone());
        });
    }
}

impl Workspace {
    /// Gives the drawings the colours of the window and the radius of their corners.
    pub(super) fn dress_stage(&self, cx: &mut Context<Self>) {
        let Some(part) = &self.parts.part else { return };
        let stage = &self.parts.stage;
        let mut sheet = self.sheet_theme();
        // There is nothing to put on a grid here.
        sheet.grid = sheet.ground;
        stage.symbol.update(cx, |canvas, cx| {
            canvas.set_corners(Corners::all(px(RADIUS)));
            if !canvas.drawer().is_dressed(&sheet) {
                canvas.change(cx).dress(sheet);
            }
        });
        let board = &part.board.board;
        let copper: Vec<_> = board.copper().collect();
        let mut theme = self.theme_of_board(board, &copper);
        theme.board = theme.ground;
        stage.footprint.update(cx, |canvas, cx| {
            canvas.set_corners(Corners::all(px(RADIUS)));
            if !canvas.drawer().is_dressed(&theme) {
                canvas.change(cx).dress(theme.clone());
            }
        });
        let (mask, still) = (self.board_3d.options.colour, cx.reduce_motion());
        stage.model.update(cx, |canvas, cx| {
            canvas.set_corners(Corners::all(px(RADIUS)));
            if !canvas.drawer().is_dressed(&theme, mask, still) {
                canvas.change(cx).dress(theme, mask, still);
            }
        });
    }

    /// Follows the pointer over a drawing, which fills `area` of the window.
    pub(super) fn point_at_part(&mut self, drawing: Drawing, at: Point<Pixels>, area: Rect, cx: &mut Context<Self>) {
        if let Some((dragged, last)) = self.parts.stage.dragged {
            self.parts.stage.dragged = Some((dragged, at));
            return self.drag_part(dragged, pixels(at - last), cx);
        }
        let lit = self.pins_under(drawing, on_canvas(at, area), cx);
        self.light_pins(lit, cx);
    }

    /// The pins or the pad at a place on a drawing.
    fn pins_under(&self, drawing: Drawing, at: [f64; 2], cx: &Context<Self>) -> Option<usize> {
        let stage = &self.parts.stage;
        let bench = &self.parts.part.as_ref()?.bench;
        let footprint = stage.footprint.read(cx).drawer();
        match drawing {
            Drawing::Symbol => bench.of_sheet_net(stage.symbol.read(cx).drawer().net_under(at)?),
            Drawing::Footprint => bench.of_board_net(footprint.net_under(at)?),
            Drawing::Model => bench.of_board_net(footprint.net_at(stage.model.read(cx).drawer().place_under(at)?)?),
        }
    }

    /// Lights some joined pins, with all their pads, in all three drawings.
    pub(super) fn light_pins(&mut self, lit: Option<usize>, cx: &mut Context<Self>) {
        if self.parts.lit == lit {
            return;
        }
        self.parts.lit = lit;
        let Some(part) = &self.parts.part else { return };
        let bench = &part.bench;
        let on_sheet = lit.and_then(|lit| bench.joined.get(lit)?.on_sheet);
        let on_board = lit.map(|lit| bench.board_net(lit));
        let stage = &self.parts.stage;
        stage
            .symbol
            .update(cx, |canvas, cx| canvas.change(cx).light_alone(on_sheet));
        stage
            .footprint
            .update(cx, |canvas, cx| canvas.change(cx).light_alone(on_board));
        stage
            .model
            .update(cx, |canvas, cx| canvas.change(cx).light_alone(on_board));
        cx.notify();
    }

    fn drag_part(&self, drawing: Drawing, by: [f64; 2], cx: &mut Context<Self>) {
        let stage = &self.parts.stage;
        match drawing {
            Drawing::Symbol => stage.symbol.update(cx, |canvas, cx| canvas.change(cx).eye.pan(by)),
            Drawing::Footprint => stage.footprint.update(cx, |canvas, cx| canvas.change(cx).eye.pan(by)),
            Drawing::Model => stage.model.update(cx, |canvas, cx| canvas.change(cx).eye.turn(by)),
        }
    }

    /// Takes hold of a drawing.
    pub(super) fn grab_part(&mut self, drawing: Drawing, at: Point<Pixels>, area: Rect, cx: &mut Context<Self>) {
        self.light_pins(None, cx);
        self.parts.stage.dragged = Some((drawing, at));
        if drawing == Drawing::Model {
            let place = on_canvas(at, area);
            let model = &self.parts.stage.model;
            model.update(cx, |canvas, cx| canvas.change(cx).grab(place));
        }
    }

    pub(super) fn let_go_of_part(&mut self) {
        self.parts.stage.dragged = None;
    }

    pub(super) fn is_dragging_part(&self) -> bool {
        self.parts.stage.dragged.is_some()
    }

    /// Zooms a drawing about the pointer.
    pub(super) fn zoom_part(&mut self, drawing: Drawing, e: &ScrollEvent, area: Rect, cx: &mut Context<Self>) {
        let at = on_canvas(e.position, area);
        // As on the other drawings, a wheel goes in steps that glide.
        let (by, step) = match e.delta {
            ScrollDelta::Pixels(by) => (pixels(by)[1].clamp(-120., 120.) * 0.006, false),
            ScrollDelta::Lines(by) => (f64::from(by.y).clamp(-4., 4.) * 0.3, true),
        };
        let stage = &self.parts.stage;
        match drawing {
            Drawing::Symbol => stage
                .symbol
                .update(cx, |canvas, cx| canvas.change(cx).eye.zoom_at(at, by.exp())),
            Drawing::Footprint => stage
                .footprint
                .update(cx, |canvas, cx| canvas.change(cx).eye.zoom_at(at, by.exp())),
            Drawing::Model => stage
                .model
                .update(cx, |canvas, cx| canvas.change(cx).zoom_at(at, by.exp(), step)),
        }
    }
}

/// Where a place in the window is on a canvas that fills `area`.
fn on_canvas(at: Point<Pixels>, area: Rect) -> [f64; 2] {
    let [x, y] = pixels(at);
    [x - f64::from(area.x), y - f64::from(area.y)]
}

/// How round the corners of the drawings are.
pub(super) const RADIUS: f32 = 10.;

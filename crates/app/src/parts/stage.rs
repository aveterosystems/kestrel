//! The three drawings of a part, with the pins that are pointed at lit in all of them. The window that makes a part has
//! drawings of its own of the same kind.

use std::sync::Arc;

use ecad_canvas::Canvas;
use ecad_model::{Board, LayerKind, Side};
use ecad_render::{
    Scene, SheetScene,
    three::{Library, cover_colour},
};
use gpui::{AppContext, Context, Corners, Entity, Pixels, Point, ScrollDelta, ScrollEvent, px};

use crate::{
    drawings::{
        board::{self, BoardDraw, SharedBoardOnCard},
        board_3d::Board3dDraw,
        pixels,
        schematic::{self, SheetDraw},
    },
    layout::Rect,
    workspace::Workspace,
};

/// Whose drawings they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageOf {
    Browser,
    /// The window of `making`.
    Making,
    /// The window of `proposals::new_parts`.
    Proposed,
    /// The footprint editor, which only has the model.
    Footprint,
}

/// One of the three drawings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drawing {
    Symbol,
    Footprint,
    Model,
}

/// The drawings, which are in one place at a time.
pub(crate) struct Stage {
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
    pub fn show(
        &mut self,
        sheet: Option<Arc<SheetScene>>,
        board: Arc<Scene>,
        library: &Library,
        cx: &mut Context<Workspace>,
    ) {
        self.dragged = None;
        self.symbol.update(cx, |canvas, cx| canvas.change(cx).show_alone(sheet));
        self.footprint
            .update(cx, |canvas, cx| canvas.change(cx).show_alone(board.clone()));
        self.model.update(cx, |canvas, cx| {
            canvas.change(cx).show_alone(board, library.clone());
        });
    }

    /// Shows a changed model of the same part, seen from where the user looks at it now.
    pub fn show_model(&self, board: Arc<Scene>, library: Library, cx: &mut Context<Workspace>) {
        self.model
            .update(cx, |canvas, cx| canvas.change(cx).show_changed(board, library));
    }

    fn drag(&self, drawing: Drawing, by: [f64; 2], cx: &mut Context<Workspace>) {
        match drawing {
            Drawing::Symbol => self.symbol.update(cx, |canvas, cx| canvas.change(cx).eye.pan(by)),
            Drawing::Footprint => self.footprint.update(cx, |canvas, cx| canvas.change(cx).eye.pan(by)),
            Drawing::Model => self.model.update(cx, |canvas, cx| canvas.change(cx).eye.turn(by)),
        }
    }
}

impl Workspace {
    fn stage(&self, of: StageOf) -> Option<&Stage> {
        match of {
            StageOf::Browser => Some(&self.parts.stage),
            StageOf::Making => self.making.stage.as_ref(),
            StageOf::Proposed => self.proposals.looked_at.stage.as_ref(),
            StageOf::Footprint => self.footprint.open.as_ref()?.body.stage.as_ref(),
        }
    }

    fn stage_mut(&mut self, of: StageOf) -> Option<&mut Stage> {
        match of {
            StageOf::Browser => Some(&mut self.parts.stage),
            StageOf::Making => self.making.stage.as_mut(),
            StageOf::Proposed => self.proposals.looked_at.stage.as_mut(),
            StageOf::Footprint => self.footprint.open.as_mut()?.body.stage.as_mut(),
        }
    }

    /// Gives the drawings the colours of the window and the radius of their corners.
    pub(crate) fn dress_stage(&self, of: StageOf, board: &Board, cx: &mut Context<Self>) {
        let Some(stage) = self.stage(of) else { return };
        let mut sheet = self.sheet_theme();
        // There is nothing to put on a grid here.
        sheet.grid = sheet.ground;
        stage.symbol.update(cx, |canvas, cx| {
            canvas.set_corners(Corners::all(px(RADIUS)));
            if !canvas.drawer().is_dressed(&sheet) {
                canvas.change(cx).dress(sheet);
            }
        });
        let copper: Vec<_> = board.copper().collect();
        let theme = self.theme_without_board(board, &copper);
        stage.footprint.update(cx, |canvas, cx| {
            canvas.set_corners(Corners::all(px(RADIUS)));
            if !canvas.drawer().is_dressed(&theme) {
                canvas.change(cx).dress(theme.clone());
            }
        });
        let still = cx.reduce_motion();
        // As on the board that the part is for.
        let mask = cover_colour(&self.design.board, LayerKind::Mask, Side::Top);
        stage.model.update(cx, |canvas, cx| {
            canvas.set_corners(Corners::all(px(RADIUS)));
            if !canvas.drawer().is_dressed(&theme, Some(mask), still) {
                canvas.change(cx).dress(theme, Some(mask), still);
            }
        });
    }

    /// Follows the pointer over a drawing, which fills `area` of the window.
    pub(super) fn point_at_part(
        &mut self,
        (of, drawing): (StageOf, Drawing),
        at: Point<Pixels>,
        area: Rect,
        cx: &mut Context<Self>,
    ) {
        let Some(stage) = self.stage_mut(of) else { return };
        if let Some((dragged, last)) = stage.dragged {
            stage.dragged = Some((dragged, at));
            return stage.drag(dragged, pixels(at - last), cx);
        }
        if of == StageOf::Browser {
            let lit = self.pins_under(drawing, on_canvas(at, area), cx);
            self.light_pins(lit, cx);
        }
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

    /// Takes hold of a drawing.
    pub(super) fn grab_part(
        &mut self,
        (of, drawing): (StageOf, Drawing),
        at: Point<Pixels>,
        area: Rect,
        cx: &mut Context<Self>,
    ) {
        if of == StageOf::Browser {
            self.light_pins(None, cx);
        }
        let Some(stage) = self.stage_mut(of) else { return };
        stage.dragged = Some((drawing, at));
        if drawing == Drawing::Model {
            let place = on_canvas(at, area);
            stage.model.update(cx, |canvas, cx| canvas.change(cx).grab(place));
        }
    }

    pub(super) fn let_go_of_part(&mut self, of: StageOf) {
        if let Some(stage) = self.stage_mut(of) {
            stage.dragged = None;
        }
    }

    pub(super) fn is_dragging_part(&self, of: StageOf) -> bool {
        self.stage(of).is_some_and(|stage| stage.dragged.is_some())
    }

    /// Zooms a drawing about the pointer.
    pub(super) fn zoom_part(
        &mut self,
        (of, drawing): (StageOf, Drawing),
        e: &ScrollEvent,
        area: Rect,
        cx: &mut Context<Self>,
    ) {
        let Some(stage) = self.stage(of) else { return };
        let at = on_canvas(e.position, area);
        // As on the other drawings, a wheel goes in steps that glide.
        let (by, step) = match e.delta {
            ScrollDelta::Pixels(by) => (pixels(by)[1].clamp(-120., 120.) * 0.006, false),
            ScrollDelta::Lines(by) => (f64::from(by.y).clamp(-4., 4.) * 0.3, true),
        };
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
pub(crate) const RADIUS: f32 = 10.;

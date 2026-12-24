//! Opening a board, bringing things into view and turning it over.

use std::sync::Arc;

use ecad_model::{Point, Rect, Side};
use ecad_render::{Item, Light, Painting};
use gpui::{App, AppContext, Context};

use crate::{
    drawings::{
        DrawingId,
        board::{BoardDraw, CLOSE},
    },
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// Changes how the board is drawn or looked at, and draws it again.
    pub(crate) fn update_board(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut BoardDraw)) {
        self.board_canvas.update(cx, |b, cx| change(b.change(cx)));
    }

    /// Goes over to the design that is open now.
    pub(crate) fn board_opened(&mut self, cx: &mut Context<Self>) {
        self.lighting = None;
        let scene = self.design.scene.clone();
        self.update_board(cx, |b| {
            b.eye.show(scene.outline);
            (b.scene, b.light, b.painting) = (scene, None, None);
        });
        self.board_3d_opened(cx);
    }

    /// Lights the net that is selected, from the place that was clicked if there was one, and otherwise brings what
    /// is selected into view.
    pub(crate) fn show_on_board(&mut self, from: Option<Point>, cx: &mut Context<Self>) {
        let scene = self.design.scene.clone();
        self.lighting = None;
        let nets = self.lit_nets();
        if nets.is_empty() {
            self.light_board(None, cx);
        } else {
            let made = cx.background_spawn({
                let scene = scene.clone();
                async move { Arc::new(scene.light(&nets, from)) }
            });
            self.lighting = Some(cx.spawn(async move |this, cx| {
                let light = made.await;
                // The window may be gone by now.
                let _ = this.update(cx, |this, cx| this.light_board(Some(light), cx));
            }));
        }
        if from.is_some() {
            return;
        }
        let design = self.design.clone();
        if let [p, ..] = *self.selected_parts()
            && let Some(f) = design.board.footprints.get(p)
            && !f.pads.is_empty()
        {
            self.see_board_side(f.side == Side::Bottom, cx);
        }
        let mut area = Rect::EMPTY;
        let mut add = |i: Item| area = area.union(scene.item_bounds(i));
        match &self.selection {
            Selection::Nothing | Selection::Drawn(_) => {}
            Selection::Tracks(l) => l.iter().for_each(|&i| add(Item::Track(i as u32))),
            Selection::Vias(l) => l.iter().for_each(|&i| add(Item::Via(i as u32))),
            Selection::Parts(l) => l.iter().for_each(|&i| add(Item::Footprint(i as u32))),
            Selection::Net(n) => {
                let board = &design.board;
                (0..)
                    .zip(board.tracks.iter())
                    .filter(|t| t.1.net == *n)
                    .for_each(|t| add(Item::Track(t.0)));
                (0..)
                    .zip(board.vias.iter())
                    .filter(|v| v.1.net == *n)
                    .for_each(|v| add(Item::Via(v.0)));
                design
                    .net(*n)
                    .pins
                    .iter()
                    .for_each(|&(p, k)| add(Item::Pad(p as u32, k as u32)));
            }
        }
        self.reveal_on_board(area, cx);
    }

    /// Brings an area into view on every drawing of the board.
    pub(crate) fn reveal_on_board(&self, area: Rect, cx: &mut Context<Self>) {
        self.update_board(cx, |b| b.eye.reveal(area, CLOSE));
        self.update_board_3d(cx, |s| s.eye.reveal(area));
    }

    /// Paints results over every drawing of the board, or takes them off.
    pub(crate) fn paint_board(&self, painting: Option<Arc<Painting>>, cx: &mut Context<Self>) {
        self.update_board_3d(cx, |s| s.painting = painting.clone());
        self.update_board(cx, |b| b.painting = painting);
    }

    fn light_board(&self, light: Option<Arc<Light>>, cx: &mut Context<Self>) {
        self.update_board_3d(cx, |s| s.light = light.clone());
        self.update_board(cx, |b| b.light = light);
    }

    /// Whether the drawing being worked on shows the bottom of the board.
    fn sees_bottom(&self, cx: &App) -> bool {
        match self.active_drawing() {
            DrawingId::Solid => self.board_3d.canvas.read(cx).drawer().eye.below(),
            _ => self.board_shows.flipped,
        }
    }

    pub(crate) fn turn_board_over(&mut self, cx: &mut Context<Self>) {
        let below = !self.sees_bottom(cx);
        self.see_board_side(below, cx);
    }

    /// Turns every drawing of the board to one side of it.
    pub(crate) fn see_board_side(&mut self, below: bool, cx: &mut Context<Self>) {
        if self.board_3d.shown && self.board_3d.canvas.read(cx).drawer().eye.below() != below {
            self.update_board_3d(cx, |s| s.eye.turn_over());
        }
        if self.board_shows.flipped != below {
            self.board_shows.flipped = below;
            if self.board_3d.shown && self.board_3d.pane == 1 {
                // It is out of sight, so it does not have to be seen turning.
                self.update_board(cx, |b| b.eye.flip(below));
            }
            let last = self.board_shows.seen.len().saturating_sub(1);
            self.set_layer(if below { last } else { 0 }, cx);
        }
    }

    /// The two ends being measured, and whether the second is placed. Until then it follows the pointer.
    pub(super) fn measured_span(&self) -> Option<(Point, Point, bool)> {
        let (a, b) = self.pointer.measured?;
        Some((
            a,
            b.or(self.pointer.spot.filter(|p| p.0 == DrawingId::Board).map(|p| p.1))?,
            b.is_some(),
        ))
    }
}

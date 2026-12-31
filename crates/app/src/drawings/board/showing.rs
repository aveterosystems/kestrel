//! Opening a board, bringing things into view and turning it over.

use std::sync::Arc;

use ecad_model::{Point, Rect, Side};
use ecad_render::{Item, Light, Painting};
use gpui::{App, AppContext, Context};

use crate::{
    drawings::{
        DrawingId,
        board::{BoardDraw, CLOSE, Of, shown::Shown},
    },
    workspace::{Selection, Workspace, drawn},
};

impl Workspace {
    /// Changes how the board is drawn or looked at, and draws it again.
    pub(crate) fn update_board(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut BoardDraw)) {
        self.board_canvas.update(cx, |b, cx| change(b.change(cx)));
    }

    /// Goes over to the design that is open now.
    pub(crate) fn board_opened(&mut self, cx: &mut Context<Self>) {
        self.board_replaced(cx);
        let outline = self.design.scene.outline;
        self.update_board(cx, |b| match b.film.is_empty() {
            true => b.eye.show(outline),
            // The film goes on from where it is looked at.
            false => b.eye.reaches(outline),
        });
        self.board_3d_opened(cx);
    }

    /// Draws another board from the same place.
    pub(crate) fn board_replaced(&mut self, cx: &mut Context<Self>) {
        self.lighting = None;
        let (scene, version) = (self.design.scene.clone(), self.editing.version);
        self.update_board(cx, |b| {
            (b.light, b.painting) = (None, None);
            match b.film.is_empty() {
                true => b.shown = Shown::new(scene.clone(), version),
                false => b.shown.replace(scene.clone(), version),
            }
            b.eye.reaches(scene.outline);
        });
        self.update_board_3d(cx, |s| s.go_to(scene));
    }

    /// Lights the net that is selected, from the place that was clicked if there was one, and otherwise brings what
    /// is selected into view.
    pub(crate) fn show_on_board(&mut self, from: Option<Point>, cx: &mut Context<Self>) {
        self.light_selected(from, cx);
        if from.is_some() {
            return;
        }
        let design = self.design.clone();
        if let Some(&p) = self.selected_parts().first()
            && let Some(f) = design.board.footprints.get(p)
            && !f.pads.is_empty()
        {
            self.see_board_side(f.side == Side::Bottom, cx);
        }
        let mut area = Rect::EMPTY;
        let mut add = |i: Item| area = area.union(i.bounds(&design.board));
        match &self.selection {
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
            _ => self.selected_on_board().into_iter().map(drawn).for_each(add),
        }
        if self.assembly.is_some() && !area.is_empty() {
            self.reveal_to_build(area, cx);
        } else {
            self.reveal_on_board(area, cx);
        }
    }

    /// Lights the net that is selected, the parts to place while the board is built, or what the rules on show cover. It
    /// goes out from a place if there is one.
    pub(crate) fn light_selected(&mut self, from: Option<Point>, cx: &mut Context<Self>) {
        self.lighting = None;
        let (nets, parts) = (self.lit_nets(), self.parts_to_light());
        let items = self.items_of_rules().unwrap_or_default();
        if nets.is_empty() && parts.is_empty() && items.is_empty() {
            self.light_board(None, cx);
            return;
        }
        let scene = self.design.scene.clone();
        let made = cx.background_spawn(async move {
            let what = Arc::new(match parts[..] {
                [] if nets.is_empty() => scene.light_items(&items),
                [] => scene.light(&nets, from),
                _ => scene.light_parts(&parts),
            });
            Of { scene, what }
        });
        self.lighting = Some(cx.spawn(async move |this, cx| {
            let light = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| this.light_board(Some(light), cx));
        }));
    }

    /// Brings an area into view on every drawing of the board.
    pub(crate) fn reveal_on_board(&self, area: Rect, cx: &mut Context<Self>) {
        self.update_board(cx, |b| b.eye.reveal(area, CLOSE));
        self.update_board_3d(cx, |s| s.eye.reveal(area));
    }

    /// Paints results over every drawing of the board, or takes them off.
    pub(crate) fn paint_board(&self, painting: Option<Of<Painting>>, cx: &mut Context<Self>) {
        self.update_board_3d(cx, |s| {
            s.painting = painting.clone();
            s.stand_in_air(None);
        });
        self.update_board(cx, |b| b.painting = painting);
    }

    fn light_board(&self, light: Option<Of<Light>>, cx: &mut Context<Self>) {
        self.update_board_3d(cx, |s| s.light = light.clone());
        self.update_board(cx, |b| b.light = light);
    }

    /// Whether the drawing being worked on shows the bottom of the board.
    pub(crate) fn sees_bottom(&self, cx: &App) -> bool {
        match self.active_drawing() {
            DrawingId::Solid => self.board_3d.canvas.read(cx).drawer().eye.below(),
            _ => self.board_shows.flipped,
        }
    }

    pub(crate) fn turn_board_over(&mut self, cx: &mut Context<Self>) {
        let below = !self.sees_bottom(cx);
        self.see_board_side(below, cx);
        self.build_side(if below { Side::Bottom } else { Side::Top }, cx);
    }

    /// Turns every drawing of the board to one side of it.
    pub(crate) fn see_board_side(&mut self, below: bool, cx: &mut Context<Self>) {
        if self.board_3d.canvas.read(cx).drawer().eye.below() != below {
            self.update_board_3d(cx, |s| s.eye.turn_over());
        }
        if self.board_shows.flipped != below {
            self.board_shows.flipped = below;
            if self.board_3d.shown && self.board_3d.pane == 1 {
                // It is out of sight, so it does not have to be seen turning.
                self.update_board(cx, |b| b.eye.flip(below));
            }
            let last = self.board_shows.seen.len().saturating_sub(1);
            // A track that is on its way stays on its layer.
            if !self.routing.is_under_way() {
                self.set_layer(if below { last } else { 0 }, cx);
            }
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

#[cfg(test)]
mod tests {
    use crate::{example, workspace::tests::open};

    /// What is selected is only outlined on a drawing with the numbers that the selection goes by.
    #[gpui::test]
    fn a_design_that_was_opened_shows_what_is_selected(cx: &mut gpui::TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        view.update(cx, |this, cx| {
            this.set_design(example::design(), None, cx);
            let drawn = this.board_canvas.read(cx).drawer().shown.wanted.version;
            assert_eq!(drawn, this.editing.version);
        });
    }
}

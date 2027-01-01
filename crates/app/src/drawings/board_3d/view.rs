//! Keeping the 3D view up to date with the design, the window and what is selected.

use std::sync::Arc;

use ecad_model::{LayerId, LayerKind, Side};
use ecad_render::{LayerMode, Theme, rgb, three::Face};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, div};

use crate::{
    drawings::{
        DrawingId, Thing,
        board_3d::{
            Board3dDraw, Options3d,
            draw::{Look3d, Stage},
            eye::Eye3d,
        },
        shows::OtherLayers,
    },
    workspace::{View, Workspace},
};

/// What the board stands before, in dark and in light. Black parts and the edge of the board stand out from both.
const BACKDROP: [u32; 2] = [0xa6a8ab, 0xd6d8da];

impl Workspace {
    /// Changes how the board in 3D is drawn or looked at, and draws it again.
    pub(crate) fn update_board_3d(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Board3dDraw)) {
        self.board_3d.canvas.update(cx, |b, cx| change(b.change(cx)));
    }

    /// Goes over to the design that is open now.
    pub(crate) fn board_3d_opened(&mut self, cx: &mut Context<Self>) {
        let (scene, library) = (self.design.scene.clone(), self.design.library.clone());
        self.board_3d.options = Options3d::default();
        self.board_3d.shown = false;
        self.update_board_3d(cx, |s| {
            (s.scene, s.library, s.slow) = (scene, library, 0);
            (s.light, s.painting, s.veils) = (None, None, None);
            (s.since, s.next) = (vec![], None);
            s.eye = Eye3d::new(s.scene.outline);
            s.stage = Stage::Hidden;
        });
    }

    /// Shows or puts away the board in 3D when what the window shows has changed.
    pub(crate) fn sync_board_3d(&mut self, cx: &mut Context<Self>) {
        let twin = self.settings.layout.twin && self.view == View::Split;
        let to = match self.design.has_board {
            true if twin => Some(0),
            true if self.split_in_3d => Some(1),
            _ => None,
        };
        let flat = self.board_canvas.read(cx).drawer().eye.goal();
        match (self.board_3d.shown, to) {
            (false, Some(pane)) => {
                self.update_board_3d(cx, |s| s.enter((pane == 1).then_some(flat)));
                self.board_3d.pane = pane;
            }
            (true, Some(pane)) => self.board_3d.pane = pane,
            (true, None) => {
                let flat = (self.board_3d.pane == 1).then_some(flat);
                self.update_board_3d(cx, |s| s.leave(flat));
            }
            (false, None) => {}
        }
        self.board_3d.shown = to.is_some();
    }

    fn board_3d_look(&self, cx: &App) -> Look3d {
        let shows = &self.board_shows;
        let design = &self.design;
        let options = &self.board_3d.options;
        let on = |id| shows.extras.contains(id);
        let layers = design.board.layers.iter().take(128).enumerate();
        let visible = layers.filter_map(|(i, l)| {
            let id = LayerId(i as u8);
            let show = match l.kind {
                LayerKind::Copper(_) => design
                    .copper_at(id)
                    .and_then(|k| shows.seen.get(k).copied())
                    .unwrap_or(true),
                LayerKind::Edge => true,
                LayerKind::Silk => on("silk"),
                LayerKind::Mask => options.mask,
                LayerKind::Paste => on("paste"),
                _ => false,
            };
            show.then_some(id)
        });
        Look3d {
            visible: visible.collect(),
            active: design.facts.copper.get(shows.layer).copied().unwrap_or(LayerId(0)),
            mode: match shows.others {
                OtherLayers::Hide => LayerMode::Only,
                _ => LayerMode::All,
            },
            theme: Arc::new(Theme {
                ground: rgb(if self.theme.dark { BACKDROP[0] } else { BACKDROP[1] }),
                ..self.board_theme()
            }),
            mask: None,
            paste: on("paste"),
            parts: options.parts,
            not_placed: options.not_placed,
            body: options.board,
            spread: f64::from(options.spread),
            cut: options.at,
            selected: self.selected_items(),
            hovered: match self.pointer.over {
                Some(Thing::Board(i)) => Some(i),
                _ => None,
            },
            still: cx.reduce_motion(),
        }
    }

    /// The board in 3D for one of the panes, if it shows there now, and whether it covers all that is under it.
    pub(crate) fn board_3d_view(&self, pane: usize, cx: &mut Context<Self>) -> Option<(AnyElement, bool)> {
        let part = self.board_3d.canvas.read(cx).drawer().opacity();
        if self.board_3d.pane != pane || !self.board_3d.shown && part == 0. {
            return None;
        }
        let look = self.board_3d_look(cx);
        let corners = self.pane_corners(pane);
        self.board_3d.canvas.update(cx, |b, cx| {
            b.set_corners(corners);
            if b.drawer().look != look {
                b.change(cx).look_at(look);
            }
        });
        let body = div()
            .absolute()
            .inset_0()
            .opacity(part)
            .child(self.board_3d.canvas.clone())
            // Under whatever else is written over the board.
            .children(self.board_3d_names());
        Some((body.into_any_element(), part == 1.))
    }

    /// The board in 3D in an area of its own.
    pub(crate) fn board_3d_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let failed = self.board_3d.canvas.read(cx).drawer().failed().map(str::to_owned);
        let list = self.board_3d_view(0, cx).into_iter().map(|v| v.0).collect();
        self.drawing_view(DrawingId::Solid, list, failed, cx)
    }

    pub(crate) fn run_board_3d(&mut self, id: &str, cx: &mut Context<Self>) {
        match id {
            "see-top" => {
                self.update_board_3d(cx, |s| s.eye.face_on(Face::Top));
                self.build_side(Side::Top, cx);
            }
            "see-turned" => self.update_board_3d(cx, |s| s.eye.turned()),
            "see-bottom" => {
                self.update_board_3d(cx, |s| s.eye.face_on(Face::Bottom));
                self.build_side(Side::Bottom, cx);
            }
            "see-iso" => self.update_board_3d(cx, |s| s.eye.face_on(Face::Corner)),
            "ortho" => {
                self.board_3d.options.flat = !self.board_3d.options.flat;
                let flat = self.board_3d.options.flat;
                self.update_board_3d(cx, |s| s.eye.lens(flat));
            }
            "bodies" => self.board_3d.options.parts = !self.board_3d.options.parts,
            _ => {}
        }
        cx.notify();
    }
}

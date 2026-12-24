//! Keeping the 3D view up to date with the design, the window and what is selected.

use std::sync::Arc;

use ecad_model::{LayerId, LayerKind};
use ecad_render::{LayerMode, rgb, three::Face};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, div, px};

use crate::{
    drawings::{
        DrawingId, Thing,
        board_3d::{
            Board3dDraw, MASKS, Options3d,
            draw::{Look3d, Stage},
            eye::Eye3d,
        },
        shows::OtherLayers,
    },
    workspace::{View, Workspace},
};

impl Workspace {
    /// Changes how the board in 3D is drawn or looked at, and draws it again.
    pub fn update_board_3d(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut Board3dDraw)) {
        self.solid.update(cx, |b, cx| f(b.change(cx)));
    }

    /// Goes over to the design that is open now.
    pub fn board_3d_opened(&mut self, cx: &mut Context<Self>) {
        let (scene, library) = (self.design.scene.clone(), self.design.library.clone());
        self.body = Options3d::default();
        self.solid_on = false;
        self.update_board_3d(cx, |s| {
            (s.scene, s.library, s.light, s.slow) = (scene, library, None, 0);
            s.eye = Eye3d::new(s.scene.outline);
            s.stage = Stage::Hidden;
        });
    }

    /// Shows or puts away the board in 3D when what the window shows has changed.
    pub fn sync_board_3d(&mut self, cx: &mut Context<Self>) {
        let twin = self.set.layout.twin && self.view == View::Split;
        let to = match self.design.has_board {
            true if twin => Some(0),
            true if self.three_d && !self.showing_signals() => Some(1),
            _ => None,
        };
        let flat = self.board.read(cx).drawer().eye.goal();
        match (self.solid_on, to) {
            (false, Some(pane)) => {
                self.update_board_3d(cx, |s| s.enter((pane == 1).then_some(flat)));
                self.solid_at = pane;
            }
            (true, Some(pane)) => self.solid_at = pane,
            (true, None) => {
                let flat = (self.solid_at == 1).then_some(flat);
                self.update_board_3d(cx, |s| s.leave(flat));
            }
            (false, None) => {}
        }
        self.solid_on = to.is_some();
    }

    fn board_3d_look(&self, cx: &App) -> Look3d {
        let (s, d, b) = (&self.shows, &self.design, &self.body);
        let on = |id| s.extras.contains(id);
        let layers = d.board.layers.iter().take(128).enumerate();
        let visible = layers.filter_map(|(i, l)| {
            let id = LayerId(i as u8);
            let show = match l.kind {
                LayerKind::Copper(_) => d.copper_at(id).and_then(|k| s.seen.get(k).copied()).unwrap_or(true),
                LayerKind::Edge => true,
                LayerKind::Silk => on("silk"),
                LayerKind::Mask => b.mask,
                LayerKind::Paste => on("paste"),
                _ => false,
            };
            show.then_some(id)
        });
        Look3d {
            visible: visible.collect(),
            active: d.facts.copper.get(s.layer).copied().unwrap_or(LayerId(0)),
            mode: match s.others {
                OtherLayers::Hide => LayerMode::Only,
                _ => LayerMode::All,
            },
            theme: Arc::new(self.board_theme()),
            mask: b.colour.and_then(|i| MASKS.get(i)).map(|m| rgb(m.1)),
            paste: on("paste"),
            parts: b.parts,
            body: b.board,
            spread: f64::from(b.spread),
            cut: b.at,
            selected: self.selected_items(),
            hovered: match self.hovered {
                Some(Thing::Board(i)) => Some(i),
                _ => None,
            },
            still: cx.reduce_motion(),
        }
    }

    /// The board in 3D for one of the panes, if it shows there now, and whether it covers all that is under it.
    pub fn board_3d_view(&self, pane: usize, cx: &mut Context<Self>) -> Option<(AnyElement, bool)> {
        let part = self.solid.read(cx).drawer().opacity();
        if self.solid_at != pane || !self.solid_on && part == 0. {
            return None;
        }
        let look = self.board_3d_look(cx);
        let radius = px(self.corner_radius());
        self.solid.update(cx, |b, cx| {
            b.set_radius(radius);
            if b.drawer().look != look {
                b.change(cx).look_at(look);
            }
        });
        let body = div().absolute().inset_0().opacity(part).child(self.solid.clone());
        Some((body.into_any_element(), part == 1.))
    }

    /// The board in 3D in an area of its own.
    pub fn board_3d_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let failed = self.solid.read(cx).drawer().failed().map(str::to_owned);
        let list = self.board_3d_view(0, cx).into_iter().map(|v| v.0).collect();
        self.drawing_view(DrawingId::Solid, list, failed, cx)
    }

    pub fn run_board_3d(&mut self, id: &str, cx: &mut Context<Self>) {
        match id {
            "see-top" => self.update_board_3d(cx, |s| s.eye.face_on(Face::Top)),
            "see-bottom" => self.update_board_3d(cx, |s| s.eye.face_on(Face::Bottom)),
            "see-iso" => self.update_board_3d(cx, |s| s.eye.face_on(Face::Corner)),
            "ortho" => {
                self.body.flat = !self.body.flat;
                let flat = self.body.flat;
                self.update_board_3d(cx, |s| s.eye.lens(flat));
            }
            "bodies" => self.body.parts = !self.body.parts,
            _ => {}
        }
        cx.notify();
    }
}

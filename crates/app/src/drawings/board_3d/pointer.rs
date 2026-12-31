//! What the pointer finds on the board in 3D, and what turning and zooming hold on to.

use ecad_model::{LayerId, Nm, Point};
use ecad_render::{Item, LayerMode, three::Hit};

use crate::drawings::{
    board_3d::Board3dDraw,
    eye::{Held, NEAR, NOTCH},
};

impl Board3dDraw {
    /// What is under a pointer, counted in interface pixels from the canvas's corner, and where on the board that is.
    pub(crate) fn hit(&self, at: [f64; 2]) -> Option<(Option<Item>, Point)> {
        let hit = self.touch(at)?;
        let item = hit.item.and_then(|i| self.now(i));
        Some((item, Point::new(hit.at[0] as Nm, hit.at[1] as Nm)))
    }

    /// Where a place this many nanometres above a copper layer shows, if that layer can be seen from here.
    pub(crate) fn on_canvas(&self, at: Point, layer: LayerId, over: f64) -> Option<[f64; 2]> {
        let (eye, look, made) = (&self.eye, &self.look, self.loaded.here()?);
        let mut copper = self.scene.board.copper();
        let nearest = if eye.below() { copper.last() } else { copper.next() };
        let open = look.spread > 0.12 || !look.body;
        let seen = match look.mode {
            LayerMode::Only => layer == look.active,
            _ => look.visible.contains(layer) && (open || nearest == Some(layer)),
        };
        let z = made.solid.scene.height_of(layer, self.spread()).filter(|_| seen)?;
        let at = eye.camera.to_pixel([at.x as f64, at.y as f64, z + over], eye.size)?;
        Some(at.map(|v| v / eye.ratio))
    }

    pub(super) fn touch(&self, at: [f64; 2]) -> Option<Hit> {
        let eye = &self.eye;
        let at = at.map(|v| v * eye.ratio);
        let made = self.loaded.here()?;
        made.solid.pick(&self.view(), at, eye.size, NEAR * eye.ratio)
    }

    /// The place in space to zoom about or turn round: what is under the pointer, or else the height of the board.
    fn anchor(&self, at: [f64; 2]) -> [f64; 3] {
        let eye = &self.eye;
        let on = || eye.camera.on(at.map(|v| v * eye.ratio), eye.size, eye.face());
        // Near the horizon that is far away, where nobody means to go.
        let near = |p: &[f64; 3]| {
            (0..2).all(|i| {
                let room = eye.volume.max[i] - eye.volume.min[i];
                (eye.volume.min[i] - room..eye.volume.max[i] + room).contains(&p[i])
            })
        };
        self.touch(at)
            .map(|h| h.at)
            .or_else(|| on().filter(near))
            .unwrap_or(eye.camera.centre)
    }

    /// Takes hold of the board where the pointer is.
    pub(crate) fn grab(&mut self, at: [f64; 2]) {
        self.eye.flight = None;
        self.eye.pivot = self.anchor(at);
    }

    pub(crate) fn zoom_at(&mut self, at: [f64; 2], factor: f64, step: bool) {
        let anchor = self.anchor(at);
        self.eye.held = Held::Nothing;
        if step {
            let mut to = self.eye.goal();
            to.zoom(anchor, factor);
            self.eye.fly(to, NOTCH, false);
        } else {
            self.eye.flight = None;
            self.eye.camera.zoom(anchor, factor);
        }
    }
}

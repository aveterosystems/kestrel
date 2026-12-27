//! A part by itself with its 3D model, for the part browser.

use std::sync::Arc;

use ecad_model::{LayerId, LayerKind, NetId, Nm, Point, mm};
use ecad_render::{Scene, Theme, rgb, three::Library};

use crate::drawings::{
    board::Of,
    board_3d::{Board3dDraw, MASKS, draw::Stage, eye::Eye3d},
    eye::Held,
};

/// How high above the board the pointer still means the pad below it, in millimetres. Legs of parts are lower, and
/// most bodies are higher.
const LEGS: f64 = 0.5;

impl Board3dDraw {
    /// Goes over to another part, with all of it in view.
    pub(crate) fn show_alone(&mut self, scene: Arc<Scene>, library: Library) {
        let layers = scene.board.layers.iter().zip(0..);
        let shown = layers.filter(|(l, _)| {
            matches!(
                l.kind,
                LayerKind::Copper(_) | LayerKind::Edge | LayerKind::Silk | LayerKind::Mask
            )
        });
        self.look.visible = shown.map(|(_, n)| LayerId(n)).collect();
        self.eye = Eye3d::new(scene.outline);
        (self.scene, self.library, self.light) = (scene, library, None);
        // The one before it says nothing about how fast this one is.
        self.slow = 0;
        self.stage = Stage::Hidden;
        self.is_alone = true;
        self.enter(None);
    }

    /// Goes over to the same part with another model or other pads, seen from where it is seen now.
    pub(crate) fn show_changed(&mut self, scene: Arc<Scene>, library: Library) {
        if !self.is_alone {
            return self.show_alone(scene, library);
        }
        (self.scene, self.library, self.light) = (scene, library, None);
    }

    /// Has all of the part in view, which stands far above its board if it is a tall one, until the user looks elsewhere.
    pub(super) fn make_room(&mut self) {
        let over = self.height(0).unwrap_or(0.).max(0.);
        if self.eye.over != over {
            self.eye.over = over;
            if self.eye.held == Held::All {
                self.eye.camera = self.eye.whole(self.eye.goal());
            }
        }
    }

    /// Whether it is drawn in these colours already.
    pub(crate) fn is_dressed(&self, theme: &Theme, mask: Option<usize>, still: bool) -> bool {
        *self.look.theme == *theme && self.look.mask == mask_of(mask) && self.look.still == still
    }

    pub(crate) fn dress(&mut self, theme: Theme, mask: Option<usize>, still: bool) {
        let mut look = self.look.clone();
        (look.theme, look.mask, look.still) = (Arc::new(theme), mask_of(mask), still);
        self.look_at(look);
    }

    /// Lights the pads on a net, or none.
    pub(crate) fn light_alone(&mut self, net: Option<NetId>) {
        self.light = net.map(|net| Of {
            what: Arc::new(self.scene.light(&[net], None)),
            scene: self.scene.clone(),
        });
    }

    /// Where on the board the pointer is, if it is on the board itself or on a leg of the part.
    pub(crate) fn place_under(&self, at: [f64; 2]) -> Option<Point> {
        let hit = self.touch(at)?;
        let is_low = hit.at[2] < self.eye.faces[0] + mm(LEGS) as f64;
        is_low.then(|| Point::new(hit.at[0] as Nm, hit.at[1] as Nm))
    }
}

fn mask_of(choice: Option<usize>) -> Option<ecad_render::Colour> {
    choice.and_then(|n| MASKS.get(n)).map(|mask| rgb(mask.1))
}

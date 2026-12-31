//! What stands in the air round the board in 3D: a field over it, and the doughnut something radiates in.

use ecad_model::{LayerId, Nm, Point};
use ecad_render::three::{Veils, Volume};
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, div, px};

use crate::{
    drawings::{
        board::Of,
        board_3d::{Board3dDraw, controls::tag},
        eye::{FLY, Held},
    },
    workspace::Workspace,
};

/// Half the room that the words at a doughnut may take, in interface pixels.
const WORDS: f32 = 180.;

impl Board3dDraw {
    /// Puts something in the air, or takes away what is there. A view of the whole board makes room for it.
    pub(crate) fn stand_in_air(&mut self, veils: Option<Of<Veils>>) {
        let air = veils.as_ref().map_or(Volume::EMPTY, |v| v.what.volume);
        self.veils = veils;
        if self.eye.air != air {
            self.eye.air = air;
            if self.eye.held == Held::All && self.eye.size[0] > 0 {
                self.eye.fly(self.eye.whole(self.eye.goal()), FLY, false);
            }
        }
    }

    /// Where the line of sight through a place on the canvas meets the plane this far above a copper layer.
    pub(crate) fn meets(&self, at: [f64; 2], layer: LayerId, over: f64) -> Option<Point> {
        let (eye, made) = (&self.eye, self.loaded.here()?);
        let z = made.solid.scene.height_of(layer, self.spread())? + over;
        let [x, y, _] = eye.camera.on(at.map(|v| v * eye.ratio), eye.size, z)?;
        Some(Point::new(x as Nm, y as Nm))
    }

    /// The highest place in the picture on the line where a doughnut is widest, in interface pixels.
    fn top_of_doughnut(&self) -> Option<[f64; 2]> {
        let eye = &self.eye;
        let doughnut = self.fitting(&self.veils)?.doughnut?;
        let seen = doughnut
            .widest()
            .filter_map(|at| eye.camera.to_pixel(at, eye.size))
            .map(|at| at.map(|v| v / eye.ratio));
        seen.min_by(|a, b| a[1].total_cmp(&b[1]))
    }
}

impl Workspace {
    /// How strong the field is where the doughnut is widest, written there.
    pub(super) fn doughnut_tag(&self, cx: &App) -> Option<AnyElement> {
        let drawer = self.board_3d.canvas.read(cx).drawer();
        let words = self.pattern_words()?;
        let [x, y] = drawer.top_of_doughnut()?.map(|v| v as f32);
        let wide = drawer.eye.size[0] as f32 / drawer.eye.ratio as f32;
        let middle = x.clamp(WORDS.min(wide / 2.), (wide - WORDS).max(wide / 2.));
        Some(
            div()
                .absolute()
                .left(px(middle - WORDS))
                .w(px(2. * WORDS))
                // Above the line, and still in the picture when that isn't.
                .top(px((y - 28.).max(8.)))
                .flex()
                .justify_center()
                .child(tag(&self.theme).child(words))
                .into_any_element(),
        )
    }
}

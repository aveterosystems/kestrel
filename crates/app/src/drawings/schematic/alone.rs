//! A symbol by itself, for the part browser.

use std::sync::Arc;

use ecad_model::{Nm, Rect};
use ecad_nets::Net;
use ecad_render::{SheetScene, SheetTheme};

use crate::drawings::schematic::SheetDraw;

/// How much of a sheet is in view at least, so that a small symbol is not blown up to thick bars.
const LEAST: Nm = 18_000_000;

impl SheetDraw {
    /// Goes over to another symbol, with all of it in view.
    pub(crate) fn show_alone(&mut self, scene: Option<Arc<SheetScene>>) {
        self.eye
            .show(scene.as_ref().map_or(Rect::EMPTY, |scene| with_room(scene.bounds)));
        (self.scene, self.light) = (scene, None);
    }

    /// Whether it is drawn in these colours already.
    pub(crate) fn is_dressed(&self, theme: &SheetTheme) -> bool {
        *self.look.theme == *theme
    }

    pub(crate) fn dress(&mut self, theme: SheetTheme) {
        self.look.theme = Arc::new(theme);
    }

    /// Lights the pins on a net, or none.
    pub(crate) fn light_alone(&mut self, net: Option<Net>) {
        let scene = self.scene.as_ref();
        self.light = net.and_then(|net| Some(Arc::new(scene?.light(&[net], None))));
    }

    /// The net of the pin under the pointer, counted in interface pixels from the canvas's corner.
    pub(crate) fn net_under(&self, at: [f64; 2]) -> Option<Net> {
        let scene = self.scene.as_ref()?;
        let found = scene.pick(&self.view(), self.eye.place(at), self.eye.near());
        found.into_iter().find_map(|item| scene.nets.net(0, item))
    }
}

fn with_room(bounds: Rect) -> Rect {
    if bounds.is_empty() {
        return bounds;
    }
    let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
    bounds.grown((LEAST - size).max(0) / 2)
}

#[cfg(test)]
mod tests {
    use ecad_model::Point;

    use super::*;

    #[test]
    fn small_symbols_keep_room_and_large_ones_fill_the_view() {
        let of = |w, h| with_room(Rect::around([Point::mm(0., 0.), Point::mm(w, h)]));
        let small = of(4., 8.);
        assert_eq!((small.min, small.max), (Point::mm(-5., -5.), Point::mm(9., 13.)));
        assert_eq!(of(30., 8.).max, Point::mm(30., 8.));
        assert!(with_room(Rect::EMPTY).is_empty());
    }
}

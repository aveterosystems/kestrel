//! A footprint by itself on its small board, for the part browser.

use std::sync::Arc;

use ecad_model::{LayerKind, NetId, Point, Side};
use ecad_parts::BOARD_MARGIN;
use ecad_render::{Item, Scene, Theme};

use crate::drawings::board::{BoardDraw, Of, shown::Shown};

impl BoardDraw {
    /// Goes over to another footprint, with all of it in view.
    pub(crate) fn show_alone(&mut self, scene: Arc<Scene>) {
        let layers = scene.board.layers.iter().zip(0..);
        let shown = layers.filter(|(l, _)| {
            matches!(l.kind, LayerKind::Copper(_))
                || l.side == Side::Top && matches!(l.kind, LayerKind::Silk | LayerKind::Courtyard)
        });
        self.look.visible = shown.map(|(_, n)| ecad_model::LayerId(n)).collect();
        // Pads say their number, and the name of their pin where there is room.
        self.look.names = true;
        self.look.part_names = false;
        self.eye.show(scene.outline.grown(-BOARD_MARGIN * 2 / 3));
        (self.shown, self.light) = (Shown::new(scene, 0), None);
    }

    /// Whether it has to be drawn anew in these colours.
    pub(crate) fn is_dressed(&self, theme: &Theme) -> bool {
        *self.look.theme == *theme
    }

    pub(crate) fn dress(&mut self, theme: Theme) {
        self.look.theme = Arc::new(theme);
    }

    /// Lights the pads on a net, or none.
    pub(crate) fn light_alone(&mut self, net: Option<NetId>) {
        let scene = self.shown.wanted.scene.clone();
        self.light = net.map(|net| Of {
            what: Arc::new(scene.light(&[net], None)),
            scene,
        });
    }

    /// The net of the pad under the pointer, counted in interface pixels from the canvas's corner.
    pub(crate) fn net_under(&self, at: [f64; 2]) -> Option<NetId> {
        self.net_at(self.eye.place(at))
    }

    /// The net of the pad at a place on the board.
    pub(crate) fn net_at(&self, place: Point) -> Option<NetId> {
        let board = &self.shown.wanted.scene.board;
        self.pick(place).into_iter().find_map(|item| match item {
            Item::Pad(part, pad) => Some(board.footprints.get(part as usize)?.pads.get(pad as usize)?.net),
            _ => None,
        })
    }
}

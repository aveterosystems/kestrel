//! Parts that are marked "Do not place": their drawing steps back, and a thin cross lies over their body.

use ecad_model::*;

use super::collect::{Collected, drawn};
use crate::{
    board::{items::bounds, layers::is_copper},
    flat::{
        palette::Palette,
        prims::{Class, Ink, Prim},
    },
    geometry::{self, Solid},
};

/// Half the width of a cross, in pixels as the user counts them.
const HALF: f32 = 0.75;

impl Collected {
    /// The class of what is drawn on a layer now. Copper and openings in the mask are there whether the part is or not.
    pub(super) fn drawing(&self, layer: LayerId, board: &Board) -> Class {
        match drawn(board, layer) {
            Class::Graphic if self.unplaced && !is_copper(board, layer) => Class::Unplaced,
            class => class,
        }
    }

    /// From corner to corner, turned with the part, and gone once the part is a few pixels small.
    pub(super) fn cross(&mut self, f: &Footprint, board: &Board) {
        let body = body(f, board);
        let [a, b, c, d] = geometry::corners(&body).map(|p| f.place.apply(p));
        let size = body.max - body.min;
        let colour = match f.side {
            Side::Bottom => Palette::CrossBottom,
            _ => Palette::CrossTop,
        };
        for (a, b) in [(a, c), (b, d)] {
            let line = Prim::new(&Solid::Line { a, b, r: 0.0 }, Class::Unplaced, 0, self.origin);
            if let Some(prim) = line.filter(|_| !body.is_empty()) {
                self.mark(Ink {
                    prim: Prim {
                        e: (size.x as f32).hypot(size.y as f32),
                        ..prim
                    },
                    colour: colour as u32,
                    grow: HALF,
                    ..Default::default()
                });
            }
        }
    }
}

/// The box around the body in the part's own frame: its pads and its assembly drawing, or else all it draws.
fn body(f: &Footprint, board: &Board) -> Rect {
    let here = Placement::default();
    let extent = |wanted: &dyn Fn(LayerId) -> bool| {
        let mut solids = vec![];
        let shapes = f.shapes.iter().filter(|s| wanted(s.layer));
        shapes.for_each(|s| geometry::shape(s, &here, &mut solids));
        bounds(&solids)
    };
    let assembly = |l: LayerId| board.layers.get(l.0 as usize).is_some_and(|l| l.kind == LayerKind::Fab);
    let pads = f.pads.iter().map(|pad| {
        // Pads are turned as they lie on the board, and not as in their part.
        let angle = pad.angle - f.place.angle;
        bounds(&geometry::pad(&Pad { angle, ..pad.clone() }, &here, (0, 0)))
    });
    let body = pads.fold(extent(&assembly), Rect::union);
    if body.is_empty() { extent(&|_| true) } else { body }
}

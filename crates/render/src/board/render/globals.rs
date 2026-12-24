//! The numbers a picture of a board is drawn with.

use ecad_model::*;

use super::{Renderer, frame::Frame};
use crate::{
    board::{
        RAMP, Scene, View,
        layers::{copper_mask, is_edge},
    },
    colour::{Colour, weaker},
    flat::{
        globals::Globals,
        palette::{BOARD, LAYERS, LIT, PALETTE, Palette, THROUGH, VIAS},
    },
};

impl Renderer {
    /// For everything that is neither lit nor painted.
    pub(super) fn globals(&self, scene: &Scene, view: &View, size: [u32; 2], frame: &Frame) -> Globals {
        let s = &view.strengths;
        let seen = Globals::seen(&view.camera, scene.origin, size, view.pixel_ratio);
        let mut layers = [[0.0; 4]; LAYERS];
        for (i, (l, _)) in frame.base.iter().enumerate() {
            let least = if is_edge(&scene.board, LayerId((*l).min(255) as u8)) {
                0.75 * view.pixel_ratio
            } else {
                0.0
            };
            layers[*l] = [(i % 4) as f32, self.levels[*l][0], self.levels[*l][1], least];
        }
        let mut palette = palette(view);
        for (place, colour) in self.ratsnest_colours(view, frame.front) {
            palette[place as usize] = colour;
        }
        let t = &view.theme;
        let colours = [t.ground, t.error, t.warning];
        let flags = self
            .flagged
            .colours(colours, &scene.outline, &view.camera, view.pixel_ratio, self.lit_by);
        for (place, colour) in flags {
            palette[place as usize] = colour;
        }
        Globals {
            flip: seen.flip * view.width,
            // Rounded places can be a few nanometres off a straight edge.
            inset: 0.5 + 24.0 * seen.scale,
            shown: frame.shown,
            active_mask: copper_mask(&scene.board, [view.active].into_iter().collect()),
            others: view.others(),
            halo: 1.2 * view.pixel_ratio,
            classes: [s.tracks, s.pads, s.vias, 1.0, 1.0, s.outlines, 1.0, 1.0],
            layers,
            palette,
            ramp: view.painting.as_ref().map_or(RAMP, |p| p.ramp),
            ..seen
        }
    }

    /// The same for something whose own middle is elsewhere.
    pub(super) fn moved(&self, base: &Globals, view: &View, origin: Point, size: [u32; 2]) -> Globals {
        let seen = Globals::seen(&view.camera, origin, size, view.pixel_ratio);
        Globals {
            centre: seen.centre,
            part: seen.part,
            ..*base
        }
    }

    /// For the lit copper alone.
    pub(super) fn lit_globals(&self, base: &Globals, view: &View, frame: &Frame) -> Globals {
        let mut g = *base;
        g.front = frame.front;
        g.classes = [1.0; 8];
        g.layers = [[0.0; 4]; LAYERS];
        let field = self.light.as_ref().and_then(|l| l.light.field.as_ref());
        let place = |l: usize| field.and_then(|f| f.layers.iter().position(|k| k.0 as usize == l));
        let active = view.active.0 as usize;
        // However many planes are lit one above the other, together they let what is below them through.
        let planes = frame.lit.iter().filter(|&&l| l != active && place(l).is_some()).count();
        let plane = 1.0 - 0.65f32.powf(1.0 / planes.max(1) as f32);
        for (i, &l) in frame.lit.iter().enumerate() {
            let area = if l == active { 0.42 } else { plane };
            g.layers[l] = [((i + 1) % 4) as f32, 1.0, area, place(l).unwrap_or(0) as f32];
        }
        if let Some(f) = field {
            let square = f.square as f64;
            let from = |centre: f64, min: Nm| ((centre - min as f64) / square) as f32;
            g.field_scale = (1.0 / (view.camera.scale * square)) as f32;
            g.field_from = [
                from(view.camera.centre[0], f.min.x),
                from(view.camera.centre[1], f.min.y),
            ];
        }
        g
    }
}

/// The colours of a view, by their place in the palette.
fn palette(view: &View) -> [Colour; PALETTE] {
    let t = &view.theme;
    let mut out = [t.faint; PALETTE];
    for (to, from) in out.iter_mut().zip(t.layers.iter().take(THROUGH)) {
        *to = *from;
    }
    // A little darker than pads, but just as solid, so tracks do not show through.
    let mix = |i: usize| t.ring[i] * 0.8 + t.ground[i] * 0.2;
    let via = [mix(0), mix(1), mix(2), t.ring[3]];
    for (place, colour) in [
        (THROUGH, t.ring),
        (VIAS, via),
        (BOARD, t.board),
        (LIT, t.gold),
        (Palette::Hole as usize, t.ground),
        (Palette::Ink as usize, t.ink),
        (Palette::Ground as usize, t.ground),
        (Palette::Gold as usize, t.gold),
        (Palette::Error as usize, t.error),
        (Palette::Action as usize, t.action),
        (Palette::ActionFaint as usize, weaker(t.action, 0.1)),
        (Palette::OnCopper as usize, t.on_copper),
        (Palette::OnGold as usize, t.on_gold),
        (Palette::Halo as usize, t.ground),
        (Palette::FlagGlow as usize, weaker(t.error, 0.25)),
    ] {
        out[place] = colour;
    }
    out
}

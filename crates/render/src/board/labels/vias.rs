//! The layers that vias join, and the names of their nets.

use ecad_model::*;

use super::{
    Labels, ViaName,
    writer::{HALO, Hand, Writer},
};
use crate::{
    board::{Scene, View, layers::is_copper, scene::Owner},
    flat::palette::Palette,
};

/// Interface pixels from the middle of a via to its edge from which on there is room for its names.
const ROOM: f32 = 13.0;

impl Labels {
    pub(super) fn write_vias(&self, scene: &Scene, view: &View, shown: &impl Fn(Owner) -> bool, writer: &mut Writer) {
        if !view.names || view.strengths.vias <= 0.0 || !is_copper(&scene.board, view.active) {
            return;
        }
        let theme = &view.theme;
        let [on_ring, on_lit] = [theme.via_on(view.active, &scene.board), theme.gold].map(|c| theme.letters_on(c));
        for v in &self.vias {
            let radius = v.radius * writer.scale;
            if radius < ROOM * writer.ratio {
                break;
            }
            let at = writer.to_pixel(v.at);
            let is_lit = view.light.as_ref().map(|l| l.nets.contains(&NetId(v.net)));
            if is_lit != Some(false) && v.layers.contains(view.active) && writer.sees(at, radius) && shown(v.of) {
                let usual = if is_lit.is_some() { on_lit } else { on_ring };
                let (colour, has_halo) = view.letters_on_net(v.net, usual);
                // They lie partly on the hole.
                let hand = if has_halo || theme.reads(colour, theme.via_hole) {
                    (colour, has_halo)
                } else {
                    (Palette::Ink, true)
                };
                self.write_via(v, at, radius, hand, writer);
            }
        }
    }

    /// The layers above the middle and the net below it.
    fn write_via(
        &self,
        v: &ViaName,
        at: [f32; 2],
        radius: f32,
        (colour, has_halo): (Palette, bool),
        writer: &mut Writer,
    ) {
        for (word, down) in [(v.span, -0.34), (v.net, 0.34)] {
            let word = &self.words[word as usize];
            // As wide as the via is there, less a little.
            let high = (radius * 0.5).min(radius * 1.75 / word.width).min(15.0 * writer.ratio);
            if word.letters.is_empty() || high < 5.0 * writer.ratio {
                continue;
            }
            let hand = Hand {
                turn: [1.0, 0.0],
                high,
                colour,
                halo: if has_halo { HALO * writer.ratio } else { 0.0 },
            };
            writer.write(word, [at[0], at[1] + down * radius], hand);
        }
    }
}

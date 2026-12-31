//! Names of parts, over or beside them.

use ecad_model::*;

use super::{
    Labels, PartName,
    writer::{Hand, Writer},
};
use crate::{
    board::{LayerMode, Scene, View, scene::Owner},
    flat::palette::Palette,
};

impl Labels {
    pub(super) fn write_parts(&self, scene: &Scene, view: &View, shown: &impl Fn(Owner) -> bool, writer: &mut Writer) {
        if !view.part_names || view.mode == LayerMode::Only {
            return;
        }
        let near = if view.camera.flipped { Side::Bottom } else { Side::Top };
        let lit = view
            .light
            .as_ref()
            .map(|light| &light.parts)
            .filter(|parts| !parts.is_empty());
        let is_lit = |p: &PartName| lit.is_none_or(|parts| parts.contains(&p.of));
        let is_wanted = |p: &&PartName| p.side == near && shown(p.of) && !view.unnamed.contains(&p.uuid);
        let mut names: Vec<_> = self.parts.iter().filter(is_wanted).collect();
        // Those of lit parts get their room first.
        names.sort_by_key(|p| !is_lit(p));
        for p in names {
            // A name that can already be read in print is not written again.
            let read = |(l, high): (LayerId, f32)| {
                view.shows(&scene.board, l)
                    && high * writer.scale > 7.0 * writer.ratio
                    && view.theme.can_read_print(l, &scene.board)
            };
            if !p.printed.is_some_and(read) {
                let picked = lit.is_some() && is_lit(p);
                self.write_part(p, if picked { Palette::Ink } else { Palette::Name }, writer);
            }
        }
    }

    fn write_part(&self, p: &PartName, colour: Palette, writer: &mut Writer) {
        let (scale, ratio) = (writer.scale, writer.ratio);
        let (a, b) = (writer.to_pixel(p.min), writer.to_pixel(p.max));
        let (w, h) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
        let word = &self.words[p.word as usize];
        let height = if p.pads > 6 { 1.1e6 } else { 0.55e6 } * scale;
        let high = height.min(15.0 * ratio).min(w.max(h) * 0.95 / word.width);
        if high < 6.5 * ratio {
            return;
        }
        // Close up the name moves off the pads, to just above the part.
        let close = scale * 1e6 > 40.0 * ratio;
        let middle = [
            (a[0] + b[0]) / 2.0,
            if close {
                a[1].min(b[1]) - 0.12e6 * scale - high * 0.7
            } else {
                (a[1] + b[1]) / 2.0
            },
        ];
        if writer.sees(middle, w.max(high * word.width)) {
            let hand = Hand {
                turn: if h > w * 1.2 && !close { [0.0, -1.0] } else { [1.0, 0.0] },
                high,
                colour,
                halo: 2.0 * ratio,
            };
            writer.write(word, middle, hand);
        }
    }
}

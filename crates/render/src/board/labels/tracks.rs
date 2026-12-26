//! Names of nets along their tracks.

use ecad_model::*;

use super::{
    Labels, TrackName,
    writer::{Hand, Writer},
};
use crate::{
    board::{Scene, View, scene::Owner},
    flat::palette::Palette,
};

impl Labels {
    pub(super) fn write_tracks(&self, scene: &Scene, view: &View, shown: &impl Fn(Owner) -> bool, writer: &mut Writer) {
        if !view.names || view.strengths.tracks <= 0.0 {
            return;
        }
        let lit = view.light.as_deref();
        for (layer, tracks) in (0..).zip(self.tracks.iter()) {
            let layer = LayerId(layer);
            // With a net lit, only its own names show, on every layer it is on.
            if !view.shows(&scene.board, layer) || (lit.is_none() && layer != view.active) {
                continue;
            }
            let copper = view.theme.layers.get(layer.0 as usize);
            let colour = view.theme.letters_on(copper.copied().unwrap_or(view.theme.faint));
            for t in tracks {
                let high = (t.width * 0.72 * writer.scale).min(13.0 * writer.ratio);
                if high < 5.5 * writer.ratio {
                    break;
                }
                if lit.is_none_or(|l| l.nets.contains(&NetId(t.net))) && shown(t.of) {
                    let own = view.copper_of(t.net).map(|own| view.theme.letters_on(own));
                    self.write_track(t, high, own.unwrap_or(colour), writer);
                }
            }
        }
    }

    fn write_track(&self, t: &TrackName, high: f32, colour: Palette, writer: &mut Writer) {
        let word = &self.words[t.net as usize];
        let need = (word.width + 1.0) * high;
        let (a, b) = (writer.to_pixel(t.a), writer.to_pixel(t.b));
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]);
        if len < need || word.letters.is_empty() {
            return;
        }
        let Some((nearest, furthest)) = clip(a, d, writer.half) else {
            return;
        };
        // Always reads left to right, or upwards.
        let back = d[0] < -1e-3 * len || (d[0].abs() <= 1e-3 * len && d[1] > 0.0);
        let turn = d.map(|v| if back { -v / len } else { v / len });
        let hand = Hand {
            turn,
            high,
            colour,
            halo: 0.0,
        };
        for &(from, to) in &t.free {
            let span = (to - from) * len;
            if span < need {
                continue;
            }
            // Halving the gap between names keeps each one where it was as the view moves closer.
            let n = (span / (need * 3.0)).max(1.0).log2().floor().exp2();
            let step = (to - from) / n;
            let first = ((nearest - from) / step - 0.5).ceil().max(0.0) as u32;
            let last = ((furthest - from) / step - 0.5).floor().min(n - 1.0);
            for i in (first..).take_while(|&i| i as f32 <= last).take(64) {
                let f = from + step * (i as f32 + 0.5);
                writer.write(word, [a[0] + d[0] * f, a[1] + d[1] * f], hand);
            }
        }
    }
}

/// The part of a line, from 0 to 1, that is inside a box around 0, 0.
pub(super) fn clip(a: [f32; 2], d: [f32; 2], half: [f32; 2]) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for i in 0..2 {
        if d[i].abs() < 1e-6 {
            if a[i].abs() > half[i] {
                return None;
            }
            continue;
        }
        let (p, q) = ((-half[i] - a[i]) / d[i], (half[i] - a[i]) / d[i]);
        lo = lo.max(p.min(q));
        hi = hi.min(p.max(q));
    }
    (lo < hi).then_some((lo, hi))
}

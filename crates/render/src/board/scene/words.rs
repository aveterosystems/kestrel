//! Texts of a board as solids.

use ecad_model::*;

use super::collect::{Collected, Poly, drawn};
use crate::{
    board::layers::exists,
    flat::prims::{Class, Prim},
    geometry::{self, Solid},
};

impl Collected {
    /// `part` is the footprint a text belongs to, if any.
    pub(super) fn text(&mut self, t: &Text, part: Option<&Footprint>, board: &Board) {
        if !t.visible || !exists(board, t.layer) {
            return;
        }
        let (layer, class) = (t.layer.0 as usize, drawn(board, t.layer));
        if let Some(outlines) = &t.outlines {
            for rings in outlines.iter() {
                self.poly(rings, class, layer, u32::MAX);
            }
            return;
        }
        let words = ecad_text::fill_in(&t.text, t.layer, part, board).text;
        let strokes = ecad_text::strokes(&words, &t.style);
        if t.knockout {
            return self.knockout(t, &strokes, class);
        }
        let size = t.style.size.1 as f32;
        for line in lines(t, &strokes) {
            let prim = Prim::new(&line, class, layer, self.origin);
            self.prim(prim.map(|p| Prim { e: size, ..p }));
        }
    }

    /// A filled box with the letters cut out of it.
    fn knockout(&mut self, t: &Text, strokes: &[Vec<[f64; 2]>], class: Class) {
        let Some((min, max)) = ecad_text::extent(strokes) else {
            return;
        };
        let r = ecad_text::pen(&t.style) as f64 / 2.0;
        // GetKnockoutTextMargin in KiCad's include/gr_text.h.
        // Copyright The KiCad Developers, see AUTHORS.txt for contributors.
        let by = r + r.max((t.style.size.1 as f64 / 9.0).round());
        let frame = [
            [min[0] - by, min[1] - by],
            [max[0] + by, min[1] - by],
            [max[0] + by, max[1] + by],
            [min[0] - by, max[1] + by],
        ];
        // Every stroke has to turn the same way, or two that overlap would cancel out.
        let holes = lines(t, strokes)
            .flat_map(|l| l.outline(geometry::TOLERANCE))
            .map(|mut ring| {
                if turn(&ring) < 0.0 {
                    ring.reverse();
                }
                ring
            });
        let holes: Vec<_> = holes.collect();
        self.polys.push(Poly {
            rings: self.local(&[frame.map(|p| ecad_text::place(t, p)).to_vec()]),
            cut: self.local(&holes),
            class,
            layer: t.layer.0 as usize,
            fill: None,
            mask: u32::MAX,
            owner: self.owner,
        });
    }
}

/// The strokes of a text as lines on the board.
fn lines<'a>(t: &'a Text, strokes: &'a [Vec<[f64; 2]>]) -> impl Iterator<Item = Solid> + 'a {
    let r = ecad_text::pen(&t.style) as f64 / 2.0;
    ecad_text::segments(strokes).map(move |(a, b)| Solid::Line {
        a: ecad_text::place(t, a),
        b: ecad_text::place(t, b),
        r,
    })
}

/// Twice the area of a ring, below zero when it turns the other way.
fn turn(ring: &[Point]) -> f64 {
    let first = ring.first().copied().unwrap_or_default();
    geometry::edges(ring)
        .map(|(a, b)| (a - first, b - first))
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum()
}

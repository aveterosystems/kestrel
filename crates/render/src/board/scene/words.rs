//! Texts of a board as solids.

use ecad_model::*;

use super::collect::{Collected, Poly};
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
        let (layer, class) = (t.layer.0 as usize, self.drawing(t.layer, board));
        if let Some(outlines) = &t.outlines {
            if t.knockout {
                return self.outlined_knockout(t, outlines, class);
            }
            for rings in outlines.iter() {
                self.poly(rings, class, layer, u32::MAX);
            }
            return;
        }
        let words = ecad_text::says(t, part, board).text;
        let strokes = ecad_text::strokes(&words, &t.style);
        if t.knockout {
            return self.stroked_knockout(t, &strokes, class);
        }
        let size = t.style.size.1 as f32;
        for line in lines(t, &strokes) {
            let prim = Prim::new(&line, class, layer, self.origin);
            self.prim(prim.map(|p| Prim { e: size, ..p }));
        }
    }

    fn stroked_knockout(&mut self, t: &Text, strokes: &[Vec<[f64; 2]>], class: Class) {
        let Some((min, max)) = ecad_text::extent(strokes) else {
            return;
        };
        let toward = if t.style.mirrored { -1.0 } else { 1.0 };
        let corner = |[x, y]: [f64; 2]| Point::new((x * toward).round() as Nm, y.round() as Nm);
        let pen = ecad_text::pen(&t.style) / 2;
        let around = Rect::around([corner(min), corner(max)]).grown(pen);
        // Every stroke has to turn the same way, or two that overlap would cancel out.
        let letters = lines(t, strokes).flat_map(|l| l.outline(geometry::TOLERANCE));
        self.knockout(t, &around, letters.map(|ring| turned(ring, 1.0)).collect(), class);
    }

    fn outlined_knockout(&mut self, t: &Text, outlines: &[Polygon], class: Class) {
        let upright = |p: &Point| (*p - t.at).rotated(-t.angle);
        let around = Rect::around(outlines.iter().flatten().flatten().map(upright));
        if around.is_empty() {
            return;
        }
        let rings = outlines.iter().flat_map(|glyph| glyph.iter().enumerate());
        // What is open within a letter turns the other way.
        let letters = rings.map(|(i, ring)| turned(ring.clone(), if i == 0 { 1.0 } else { -1.0 }));
        self.knockout(t, &around, letters.collect(), class);
    }

    /// A filled box with the letters cut out of it. `around` is what the letters fill, before they are turned.
    fn knockout(&mut self, t: &Text, around: &Rect, letters: Polygon, class: Class) {
        // GetKnockoutTextMargin in KiCad's include/gr_text.h.
        // Copyright The KiCad Developers, see AUTHORS.txt for contributors.
        let ninth = (t.style.size.1 as f64 / 9.0).round() as Nm;
        let around = around.grown(ninth.max(ecad_text::pen(&t.style) / 2));
        let frame = geometry::corners(&around).map(|p| p.rotated(t.angle) + t.at);
        self.polys.push(Poly {
            rings: self.local(&[frame.to_vec()]),
            cut: self.local(&letters),
            class,
            layer: t.layer.0 as usize,
            fill: None,
            mask: u32::MAX,
            owner: self.owner,
            net: NetId::NONE,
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

/// The ring, going round the way that this sign stands for.
fn turned(mut ring: Vec<Point>, way: f64) -> Vec<Point> {
    if turn(&ring) * way < 0.0 {
        ring.reverse();
    }
    ring
}

/// Twice the area of a ring, below zero when it turns the other way.
fn turn(ring: &[Point]) -> f64 {
    let first = ring.first().copied().unwrap_or_default();
    geometry::edges(ring)
        .map(|(a, b)| (a - first, b - first))
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum()
}

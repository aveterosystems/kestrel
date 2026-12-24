//! Texts: the box round one, and the letters themselves.
//!
//! Ported from `PCB_TEXT::buildBoundingHull` and `PCB_TEXT::TransformTextToPolySet` in KiCad's
//! `pcbnew/pcb_text.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, Nm, Placement, Point, Rect, Text};

use super::place_of;
use crate::outline::{Ring, TOLERANCE, line_stroke};
use crate::region::{Region, turned_out};

/// The lines a text is written with, where the text itself is: in its footprint if it has one.
#[derive(Clone, Debug, Default)]
pub struct Strokes {
    pub lines: Vec<Vec<Point>>,
    /// The width of the pen.
    pub pen: Nm,
}

/// The upright box round a text, grown and turned with it. KiCad keeps copper out of all of it.
pub(crate) fn text_box(text: &Text, strokes: &Strokes, footprint: Option<&Footprint>, grow: Nm) -> Vec<Ring> {
    let outlines = text.outlines.iter().flat_map(|glyphs| glyphs.iter().flatten());
    let points = outlines.chain(&strokes.lines).flatten();
    let place = place_of(footprint);
    let origin = place.apply(text.at);
    let bounds = Rect::around(points.map(|&p| (place.apply(p) - origin).rotated(-text.angle)));
    if bounds.is_empty() {
        return Vec::new();
    }
    let Rect { min, max } = bounds.grown(strokes.pen / 2 + TOLERANCE + grow);
    let corners = [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
    turned_out([corners.map(|p| p.rotated(text.angle) + origin).to_vec()])
}

/// Only the letters.
pub(crate) fn letters(text: &Text, strokes: &Strokes, footprint: Option<&Footprint>) -> Vec<Ring> {
    let place: Placement = place_of(footprint);
    let on_board = |ring: &Vec<Point>| -> Ring { ring.iter().map(|&p| place.apply(p)).collect() };
    let mut rings = Vec::new();
    for glyph in text.outlines.iter().flat_map(|glyphs| glyphs.iter()) {
        let outside = Region::union(&turned_out(glyph.iter().take(1).map(on_board)));
        rings.extend(outside.without(&turned_out(glyph.iter().skip(1).map(on_board))).rings);
    }
    let radius = strokes.pen as f64 / 2.0;
    for line in &strokes.lines {
        let line = on_board(line);
        rings.extend(turned_out(line.windows(2).map(|w| line_stroke(w[0], w[1], radius, 0))));
    }
    rings
}

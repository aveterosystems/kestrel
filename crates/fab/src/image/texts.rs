//! Texts as ink: drawn with a pen, as the outlines of an outline font, or cut out of a box.
//!
//! The box is that of PCB_TEXT::TransformTextToPolySet in KiCad's pcbnew/pcb_text.cpp and
//! GetKnockoutTextMargin in include/gr_text.h.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::sync::Arc;

use ecad_model::{Board, Footprint, Nm, Point, Polygon, Rect, Text};

use super::{Ink, areas};
use crate::finding::{Finding, FindingKind};
use crate::{font, variables};

pub(crate) fn inks(text: &Text, part: Option<&Footprint>, board: &Board, findings: &mut Vec<Finding>) -> Vec<Ink> {
    let text = &on_board(text, part);
    let letters = match &text.outlines {
        Some(outlines) => outlines.iter().cloned().map(Ink::Region).collect(),
        None => drawn(text, part, board, findings),
    };
    if text.knockout {
        cut_out(text, &letters)
    } else {
        letters
    }
}

/// The text where it is on the board. Its angle already is.
fn on_board(text: &Text, part: Option<&Footprint>) -> Text {
    let mut text = text.clone();
    if let Some(part) = part {
        text.at = part.place.apply(text.at);
        if let Some(outlines) = &mut text.outlines {
            let points = Arc::make_mut(outlines).iter_mut().flatten().flatten();
            points.for_each(|p| *p = part.place.apply(*p));
        }
    }
    text
}

fn drawn(text: &Text, part: Option<&Footprint>, board: &Board, findings: &mut Vec<Finding>) -> Vec<Ink> {
    let words = variables::fill_in(&text.text, text.layer, part, board);
    let mut report = |kind, what: &str| {
        findings.push(Finding {
            kind,
            what: what.to_owned(),
            layer: Some(board.layers[text.layer.0 as usize].name.clone()),
            at: Some(text.at),
        });
    };
    if let Some(name) = variables::unknown(&words) {
        report(FindingKind::UnknownVariable, name);
    }
    if let Some(face) = &text.style.face {
        report(FindingKind::OutlineFont, face);
    }
    if let Some(letter) = font::missing(&words) {
        report(FindingKind::MissingLetter, letter.encode_utf8(&mut [0; 4]));
    }
    let width = font::pen(&text.style);
    let line = |a: [f64; 2], b: [f64; 2]| Ink::Line {
        start: font::place(text, a),
        end: font::place(text, b),
        width,
    };
    let strokes = font::strokes(&words, &text.style);
    let lines = strokes.iter().flat_map(|stroke| match stroke[..] {
        [dot] => vec![line(dot, dot)],
        _ => stroke.windows(2).map(|w| line(w[0], w[1])).collect(),
    });
    lines.collect()
}

/// A box around the letters, less the letters.
fn cut_out(text: &Text, letters: &[Ink]) -> Vec<Ink> {
    let letters: Vec<Polygon> = letters.iter().flat_map(Ink::outline).collect();
    let upright = |p: Point| (p - text.at).rotated(-text.angle);
    let bounds = Rect::around(letters.iter().flatten().flatten().map(|&p| upright(p)));
    if bounds.is_empty() {
        return vec![];
    }
    let ninth = (text.style.size.1 as f64 / 9.0).round() as Nm;
    let Rect { min, max } = bounds.grown(ninth.max((font::pen(&text.style) + 1) / 2));
    let corners = [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
    let frame = corners.map(|p| p.rotated(text.angle) + text.at).to_vec();
    let left = areas::difference(&[vec![frame]], &letters);
    left.into_iter().map(Ink::Region).collect()
}

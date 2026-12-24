//! Setting one line of text, letter by letter.
//!
//! Ported from STROKE_FONT::GetTextAsGlyphs in KiCad's common/font/stroke_font.cpp, drawMarkup in
//! common/font/font.cpp and include/font/font_metrics.h.
//! Copyright (C) 2013 CERN
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::TextStyle;

use crate::glyphs::{Glyph, glyph};
use crate::layout::Stroke;
use crate::markup::{self, Node};

/// How far a line runs, up to where the next letter would start.
pub(crate) fn measure(line: &str, style: &TextStyle) -> i64 {
    measure_nodes(&markup::parse(line), style)
}

pub(crate) fn measure_nodes(nodes: &[Node], style: &TextStyle) -> i64 {
    Writer { style, out: None }.nodes(nodes, [0, 0], ' ')[0]
}

/// Adds the strokes of a line that starts at a place.
pub(crate) fn write(line: &str, style: &TextStyle, at: [i64; 2], out: &mut Vec<Stroke>) {
    let out = Some(out);
    Writer { style, out }.nodes(&markup::parse(line), at, ' ');
}

/// Writes letters from left to right, or only measures them when `out` is `None`.
struct Writer<'a> {
    style: &'a TextStyle,
    out: Option<&'a mut Vec<Stroke>>,
}

impl Writer<'_> {
    /// Gives the place after the last letter. `script` is ' ', '^' or '_'.
    fn nodes(&mut self, nodes: &[Node], mut at: [i64; 2], script: char) -> [i64; 2] {
        for node in nodes {
            at = match node {
                Node::Plain(s) => self.run(s, at, script),
                Node::Mark('~', kids) => {
                    let end = self.nodes(kids, at, script);
                    self.bar(at, end);
                    end
                }
                Node::Mark(c, kids) => self.nodes(kids, at, *c),
            };
        }
        at
    }

    fn bar(&mut self, from: [i64; 2], to: [i64; 2]) {
        if let Some(out) = &mut self.out {
            let (trim, up) = (self.style.size.0 as f64 * 0.1, self.style.size.1 as f64 * 1.23);
            out.push(vec![
                [from[0] as f64 + trim, from[1] as f64 - up],
                [to[0] as f64 - trim, to[1] as f64 - up],
            ]);
        }
    }

    fn run(&mut self, text: &str, start: [i64; 2], script: char) -> [i64; 2] {
        let mut cursor = start;
        let mut size = [self.style.size.0 as f64, self.style.size.1 as f64];
        if script != ' ' {
            size = size.map(|v| v * 0.8);
            cursor[1] += (size[1] * if script == '_' { 0.15 } else { -0.35 }) as i64;
        }
        let space = glyph(' ').width;
        let mut count = 0;
        for c in text.chars() {
            match c {
                '\t' => (cursor[0], count) = self.tab(start[0], cursor[0], count, space),
                ' ' => cursor[0] += (size[0] * space).round() as i64,
                _ => {
                    let glyph = glyph(c);
                    self.letter(glyph, cursor, size);
                    cursor[0] += (glyph.width * size[0]).round() as i64;
                }
            }
            count += 1;
        }
        [cursor[0], start[1]]
    }

    /// Where the next tab stop is, and how many letters that counts for.
    fn tab(&self, start: i64, cursor: i64, count: i64, space: f64) -> (i64, i64) {
        let full = self.style.size.0 as f64;
        let mut count = (count / 4 + 1) * 4 - 1;
        let mut x = start + (full * count as f64 + full * space) as i64;
        while x <= cursor && full >= 1.0 {
            count += 4;
            x += (full * 4.0) as i64;
        }
        (x, count)
    }

    fn letter(&mut self, glyph: &Glyph, at: [i64; 2], size: [f64; 2]) {
        let tilt = if self.style.italic { 0.125 } else { 0.0 };
        let put = |&[x, y]: &[f64; 2]| {
            let y = y * size[1];
            [x * size[0] - y * tilt + at[0] as f64, y + at[1] as f64]
        };
        if let Some(out) = &mut self.out {
            out.extend(glyph.strokes.iter().map(|s| s.iter().map(put).collect()));
        }
    }
}

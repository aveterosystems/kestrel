//! Setting one line of text, letter by letter.
//!
//! Ported from STROKE_FONT::GetTextAsGlyphs in KiCad's common/font/stroke_font.cpp, drawMarkup in
//! common/font/font.cpp and include/font/font_metrics.h.
//! Copyright (C) 2013 CERN
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::TextStyle;

use crate::glyphs::glyph;
use crate::markup::{self, Node};

/// Something on a line, around the text's own anchor, before it is mirrored or turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A letter, with the place on the baseline where it starts and how wide and high it is.
    Letter { letter: char, at: [f64; 2], size: [f64; 2] },
    /// A bar over letters.
    Bar([f64; 2], [f64; 2]),
}

impl Mark {
    /// Makes it narrower, together with all that is on its line from `start` on.
    pub(crate) fn squeeze(&mut self, start: f64, by: f64) {
        let nearer = |x: &mut f64| *x = start + (*x - start) * by;
        match self {
            Mark::Letter { at, size, .. } => {
                nearer(&mut at[0]);
                size[0] *= by;
            }
            Mark::Bar(from, to) => [from, to].into_iter().for_each(|end| nearer(&mut end[0])),
        }
    }
}

/// How far on the next letter starts after one whose size is 1.
pub(crate) type Advance<'a> = &'a dyn Fn(char) -> f64;

/// That of KiCad's letters.
pub(crate) fn kicad(letter: char) -> f64 {
    glyph(letter).width
}

/// How far a line runs, up to where the next letter would start.
pub(crate) fn measure(line: &str, style: &TextStyle, advance: Advance) -> i64 {
    measure_nodes(&markup::parse(line), style, advance)
}

pub(crate) fn measure_nodes(nodes: &[Node], style: &TextStyle, advance: Advance) -> i64 {
    let out = None;
    Writer { style, advance, out }.nodes(nodes, [0, 0], ' ')[0]
}

/// Adds what is on a line that starts at a place.
pub(crate) fn write(line: &str, style: &TextStyle, advance: Advance, at: [i64; 2], out: &mut Vec<Mark>) {
    let out = Some(out);
    Writer { style, advance, out }.nodes(&markup::parse(line), at, ' ');
}

/// Writes letters from left to right, or only measures them when `out` is `None`.
struct Writer<'a> {
    style: &'a TextStyle,
    advance: Advance<'a>,
    out: Option<&'a mut Vec<Mark>>,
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
            out.push(Mark::Bar(
                [from[0] as f64 + trim, from[1] as f64 - up],
                [to[0] as f64 - trim, to[1] as f64 - up],
            ));
        }
    }

    fn run(&mut self, text: &str, start: [i64; 2], script: char) -> [i64; 2] {
        let mut cursor = start;
        let mut size = [self.style.size.0 as f64, self.style.size.1 as f64];
        if script != ' ' {
            size = size.map(|v| v * 0.8);
            cursor[1] += (size[1] * if script == '_' { 0.15 } else { -0.35 }) as i64;
        }
        let mut count = 0;
        for letter in text.chars() {
            if letter == '\t' {
                (cursor[0], count) = self.tab(start[0], cursor[0], count);
            } else {
                if let Some(out) = self.out.as_mut().filter(|_| letter != ' ') {
                    let at = cursor.map(|v| v as f64);
                    out.push(Mark::Letter { letter, at, size });
                }
                cursor[0] += ((self.advance)(letter) * size[0]).round() as i64;
            }
            count += 1;
        }
        [cursor[0], start[1]]
    }

    /// Where the next tab stop is, and how many letters that counts for. Whatever the letters, it is where KiCad's is.
    fn tab(&self, start: i64, cursor: i64, count: i64) -> (i64, i64) {
        let (full, space) = (self.style.size.0 as f64, kicad(' '));
        let mut count = (count / 4 + 1) * 4 - 1;
        let mut x = start + (full * count as f64 + full * space) as i64;
        while x <= cursor && full >= 1.0 {
            count += 4;
            x += (full * 4.0) as i64;
        }
        (x, count)
    }
}

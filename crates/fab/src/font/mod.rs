//! Texts as the lines a pen draws, in KiCad's stroke font.
//!
//! - `glyphs`: the letters themselves.
//! - `markup`: bars over, raised and lowered text.
//!
//! Ported from KiCad's common/font/stroke_font.cpp, common/font/font.cpp, include/font/font_metrics.h,
//! common/gr_text.cpp and EDA_TEXT::GetEffectiveTextPenWidth in common/eda_text.cpp.
//! Copyright (C) 2013 CERN
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

mod glyphs;
mod markup;

use ecad_model::{HAlign, Nm, Point, Text, TextStyle, VAlign};

use glyphs::{Glyph, glyph};
use markup::Node;

/// One line of the pen, around the text's own anchor, before it is mirrored or turned.
pub(crate) type Stroke = Vec<[f64; 2]>;

/// How wide a pen draws this text.
pub(crate) fn pen(style: &TextStyle) -> Nm {
    let (w, h) = (style.size.0.abs(), style.size.1.abs());
    let usual = w as f64 / if style.bold { 5.0 } else { 8.0 };
    let pen = style.thickness.filter(|&t| t > 1).unwrap_or(usual.round() as Nm);
    pen.min((w.min(h) as f64 * 0.25).round() as Nm)
}

/// The first character of a text that the font does not have. It is drawn as a question mark.
pub(crate) fn missing(text: &str) -> Option<char> {
    text.chars().find(|&c| c >= ' ' && glyph(c).is_none())
}

pub(crate) fn strokes(text: &str, style: &TextStyle) -> Vec<Stroke> {
    // As in KiCad, an empty line at the very end does not count.
    let lines: Vec<&str> = text.strip_suffix('\n').unwrap_or(text).split('\n').collect();
    let height = style.size.1 as f64;
    let pitch = (height * 1.68 * 0.9583) as i64;
    let tall = (height * 1.17) as i64 + pitch * (lines.len() as i64 - 1);
    let pen = pen(style) as f64;
    let indent = (pen / 1.52) as i64;
    let mut y = (height - pen * 0.052) as i64;
    match style.v {
        VAlign::Top => {}
        VAlign::Middle => y -= tall / 2,
        VAlign::Bottom => y -= tall,
    }
    let mut out = vec![];
    for line in lines {
        let nodes = markup::parse(line);
        let width = Writer { style, out: None }.nodes(&nodes, [0, 0], ' ')[0];
        let x = match style.h {
            HAlign::Left => indent,
            HAlign::Centre => -width / 2,
            HAlign::Right => -(width + indent),
        };
        Writer {
            style,
            out: Some(&mut out),
        }
        .nodes(&nodes, [x, y], ' ');
        y += pitch;
    }
    out
}

/// From a text's own frame to the board.
pub(crate) fn place(text: &Text, [x, y]: [f64; 2]) -> Point {
    let x = if text.style.mirrored { -x } else { x };
    Point::new(x.round() as Nm, y.round() as Nm).rotated(text.angle) + text.at
}

/// Writes letters from left to right, or only measures them when `out` is `None`.
struct Writer<'a> {
    style: &'a TextStyle,
    out: Option<&'a mut Vec<Stroke>>,
}

impl Writer<'_> {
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

    /// Writes one run and gives the place after it. `script` is ' ', '^' or '_'.
    fn run(&mut self, text: &str, start: [i64; 2], script: char) -> [i64; 2] {
        let mut cursor = start;
        let mut size = [self.style.size.0 as f64, self.style.size.1 as f64];
        if script != ' ' {
            size = size.map(|v| v * 0.8);
            cursor[1] += (size[1] * if script == '_' { 0.15 } else { -0.35 }) as i64;
        }
        let space = glyph(' ').map_or(0.0, |g| g.width);
        let mut count = 0;
        for c in text.chars() {
            match c {
                '\t' => (cursor[0], count) = self.tab(start[0], cursor[0], count, space),
                ' ' => cursor[0] += (size[0] * space).round() as i64,
                _ => {
                    if let Some(g) = glyph(c).or_else(|| glyph('?')) {
                        self.letter(g, cursor, size);
                        cursor[0] += (g.width * size[0]).round() as i64;
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::MM;

    fn style() -> TextStyle {
        TextStyle {
            size: (MM, MM),
            thickness: Some(150_000),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Left,
            v: VAlign::Middle,
            face: None,
        }
    }

    #[test]
    fn a_bar_is_one_more_stroke() {
        assert_eq!(strokes("~{A}", &style()).len(), strokes("A", &style()).len() + 1);
    }

    #[test]
    fn characters_the_font_lacks_are_found() {
        assert_eq!(missing("5 kΩ ±1%\tµ"), None);
        assert_eq!(missing("ok 😀"), Some('😀'));
    }

    #[test]
    fn alignment_moves_the_text() {
        let left = |h| {
            let s = strokes("HH", &TextStyle { h, ..style() });
            s.iter().flatten().map(|p| p[0]).fold(f64::MAX, f64::min)
        };
        let (l, c, r) = (left(HAlign::Left), left(HAlign::Centre), left(HAlign::Right));
        assert!(l > 0.0 && c < 0.0 && r < c);
        let y = |v| strokes("H\nH", &TextStyle { v, ..style() })[0][0][1];
        assert!(y(VAlign::Top) > y(VAlign::Middle) && y(VAlign::Middle) > y(VAlign::Bottom));
        assert_eq!(strokes("H\n", &style()), strokes("H", &style()));
    }
}

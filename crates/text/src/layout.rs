//! A text of one or more lines: its pen, its strokes and its place.
//!
//! Ported from KiCad's common/font/font.cpp, common/gr_text.cpp and
//! EDA_TEXT::GetEffectiveTextPenWidth in common/eda_text.cpp.
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{HAlign, Nm, Point, Rect, Text, TextStyle, VAlign};

use crate::glyphs::glyph;
use crate::line::{Advance, Mark, kicad, measure, write};

/// One line of the pen, around the text's own anchor, before it is mirrored or turned. One with a
/// single point is a dot.
pub type Stroke = Vec<[f64; 2]>;

/// How wide a pen draws this text.
pub fn pen(style: &TextStyle) -> Nm {
    let (w, h) = (style.size.0.abs(), style.size.1.abs());
    let usual = w as f64 / if style.bold { 5.0 } else { 8.0 };
    let pen = style.thickness.filter(|&t| t > 1).unwrap_or(usual.round() as Nm);
    pen.min((w.min(h) as f64 * 0.25).round() as Nm)
}

/// How far italic letters lean for each step up.
pub const TILT: f64 = 0.125;

/// The strokes of a text in the stroke font, whatever font its style asks for.
pub fn strokes(text: &str, style: &TextStyle) -> Vec<Stroke> {
    let mut out = vec![];
    for mark in marks(text, style, &kicad) {
        match mark {
            Mark::Letter { letter, at, size } => out.extend(letter_strokes(letter, at, size, style.italic)),
            Mark::Bar(from, to) => out.push(vec![from, to]),
        }
    }
    out
}

/// The strokes of one letter that starts at a place on the baseline.
pub fn letter_strokes(letter: char, at: [f64; 2], size: [f64; 2], italic: bool) -> impl Iterator<Item = Stroke> {
    let tilt = if italic { TILT } else { 0.0 };
    let put = move |&[x, y]: &[f64; 2]| {
        let y = y * size[1];
        [x * size[0] - y * tilt + at[0], y + at[1]]
    };
    glyph(letter).strokes.iter().map(move |s| s.iter().map(put).collect())
}

/// Where each letter of a text goes when `advance` says how far on the next one starts, for a size of 1. A line that
/// would get wider than in KiCad's letters is made narrower until it fits.
pub fn marks(text: &str, style: &TextStyle, advance: Advance) -> Vec<Mark> {
    let lines: Vec<&str> = lines(text).collect();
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
        let (own, room) = (measure(line, style, advance), measure(line, style, &kicad));
        let width = own.min(room);
        let x = match style.h {
            HAlign::Left => indent,
            HAlign::Centre => -width / 2,
            HAlign::Right => -(width + indent),
        };
        let first = out.len();
        write(line, style, advance, [x, y], &mut out);
        if own > room {
            let by = room as f64 / own as f64;
            out[first..].iter_mut().for_each(|mark| mark.squeeze(x as f64, by));
        }
        y += pitch;
    }
    out
}

/// As in KiCad, an empty line at the very end does not count.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.strip_suffix('\n').unwrap_or(text).split('\n')
}

/// How wide the widest line is, without the gap after its last letter.
///
/// Ported from FONT::StringBoundaryLimits, before it adds room for the pen.
pub fn width(text: &str, style: &TextStyle) -> f64 {
    text.split('\n')
        .map(|line| measure(line, style, &kicad))
        .max()
        .unwrap_or(0) as f64
        - 0.2 * style.size.0 as f64
}

/// The box KiCad has in mind for a text, around its anchor before it is turned. It has room above and below.
///
/// Ported from EDA_TEXT::GetTextBox.
pub fn bounds(text: &str, style: &TextStyle) -> Rect {
    let height = style.size.1 as f64;
    let room = 2.0 * (pen(style) as f64 * 1.5).round();
    let tall = height + room;
    let slack = (tall * 0.17).round();
    let more_lines = lines(text).count() as f64 - 1.0;
    let bar = if text.contains("~{") { tall / 6.0 } else { 0.0 };
    let size = (
        width(text, style).max(0.0) + room,
        tall + slack + bar + more_lines * height * 1.68 * 0.9583,
    );
    let slant = if style.italic { height * 0.125 } else { 0.0 };
    let left = match (style.h, style.mirrored) {
        (HAlign::Left, false) | (HAlign::Right, true) => 0.0,
        (HAlign::Centre, _) => (slant - size.0) / 2.0,
        (HAlign::Left, true) | (HAlign::Right, false) => slant - size.0,
    };
    let top = match style.v {
        VAlign::Top => -slack,
        VAlign::Middle => -size.1 / 2.0,
        VAlign::Bottom => slack - size.1,
    };
    let corner = |x: f64, y: f64| Point::new(x.round() as Nm, y.round() as Nm);
    Rect::around([corner(left, top), corner(left + size.0, top + size.1)])
}

/// The straight lines that strokes are made of. A dot is a line without a length.
pub fn segments(strokes: &[Stroke]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> {
    strokes.iter().flat_map(|stroke| {
        let dot = (stroke.len() == 1).then(|| (stroke[0], stroke[0]));
        stroke.windows(2).map(|w| (w[0], w[1])).chain(dot)
    })
}

/// The corners of the box around some strokes.
pub fn extent(strokes: &[Stroke]) -> Option<([f64; 2], [f64; 2])> {
    let mut all = strokes.iter().flatten();
    let first = *all.next()?;
    Some(all.fold((first, first), |(a, b), p| {
        ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])])
    }))
}

/// From a text's own frame to the board.
pub fn place(text: &Text, [x, y]: [f64; 2]) -> Point {
    let x = if text.style.mirrored { -x } else { x };
    Point::new(x.round() as Nm, y.round() as Nm).rotated(text.angle) + text.at
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ecad_model::MM;

    pub(crate) fn style() -> TextStyle {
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
    fn a_dot_is_a_line_without_a_length() {
        let strokes = [vec![[1.0, 2.0]], vec![[0.0, 0.0], [3.0, 0.0], [3.0, 4.0]]];
        let found: Vec<_> = segments(&strokes).collect();
        assert_eq!(found.len(), 3);
        assert_eq!(found[0], ([1.0, 2.0], [1.0, 2.0]));
        assert_eq!(extent(&strokes), Some(([0.0, 0.0], [3.0, 4.0])));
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

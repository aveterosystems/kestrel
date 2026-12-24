//! KiCad's stroke font.
//!
//! Ported from KiCad's common/font/stroke_font.cpp, common/font/font.cpp, common/font/glyph.cpp,
//! include/font/font_metrics.h, include/markup_parser.h, common/gr_text.cpp,
//! EDA_TEXT::GetEffectiveTextPenWidth in common/eda_text.cpp, and the variables in
//! pcbnew/footprint.cpp and pcbnew/board.cpp.
//! Copyright (C) 2012 Torsten Hueter, torstenhtr <at> gmx.de
//! Copyright (C) 2013 CERN
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! - `glyphs`: the letters themselves
//! - `markup`: marks for bars, raised and lowered letters
//! - `runs`: sets one line, letter by letter
//! - `variables`: names that stand for something else

mod glyphs;
mod markup;
mod runs;
#[cfg(test)]
mod tests;
mod variables;

use ecad_model::*;

pub(crate) use glyphs::{glyph, glyph_index};
pub(crate) use variables::resolve;

use runs::{measure, write};

/// How wide a pen draws this text.
pub(crate) fn pen(style: &TextStyle) -> Nm {
    let (w, h) = (style.size.0.abs(), style.size.1.abs());
    let usual = w as f64 / if style.bold { 5.0 } else { 8.0 };
    let pen = style.thickness.filter(|&t| t > 1).unwrap_or(usual.round() as Nm);
    pen.min((w.min(h) as f64 * 0.25).round() as Nm)
}

/// How wide the widest line is, without the gap after its last letter.
///
/// Ported from FONT::StringBoundaryLimits, before it adds room for the pen.
pub(crate) fn width(text: &str, style: &TextStyle) -> f64 {
    text.split('\n').map(|line| measure(line, style)).max().unwrap_or(0) as f64 - 0.2 * style.size.0 as f64
}

/// The strokes of a text around its own anchor, before it is mirrored or turned.
pub(crate) fn strokes(text: &str, style: &TextStyle) -> Vec<Vec<[f64; 2]>> {
    let mut out = vec![];
    // As in KiCad, an empty line at the very end does not count.
    let lines: Vec<&str> = text.strip_suffix('\n').unwrap_or(text).split('\n').collect();
    let height = style.size.1 as f64;
    let pitch = (height * 1.68 * 0.9583) as i64;
    let tall = (height * 1.17) as i64 + pitch * (lines.len() as i64 - 1);
    let pen = pen(style) as f64;
    let dx = (pen / 1.52) as i64;
    let mut y = (style.size.1 as f64 - pen * 0.052) as i64;
    match style.v {
        VAlign::Top => {}
        VAlign::Middle => y -= tall / 2,
        VAlign::Bottom => y -= tall,
    }
    for line in lines {
        let width = measure(line, style);
        let x = match style.h {
            HAlign::Left => dx,
            HAlign::Centre => -width / 2,
            HAlign::Right => -(width + dx),
        };
        write(line, style, [x, y], &mut out);
        y += pitch;
    }
    out
}

/// From a text's own frame to the board.
pub(crate) fn place(t: &Text, [x, y]: [f64; 2]) -> Point {
    let x = if t.style.mirrored { -x } else { x };
    Point::new(x.round() as Nm, y.round() as Nm).rotated(t.angle) + t.at
}

/// The corners of the box around some strokes.
pub(crate) fn extent(strokes: &[Vec<[f64; 2]>]) -> Option<([f64; 2], [f64; 2])> {
    let mut all = strokes.iter().flatten();
    let first = *all.next()?;
    Some(all.fold((first, first), |(a, b), p| {
        ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])])
    }))
}

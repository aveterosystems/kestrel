//! Texts on a sheet, alone or in a box.
//!
//! Ported from KiCad's eeschema/sch_text.cpp and eeschema/sch_textbox.cpp.
//! Copyright (C) Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;

use crate::{
    geometry::Solid,
    schematic::{
        letters::{self, Lettering},
        painter::{LETTER, Level, PEN, Painter},
    },
};

impl Painter {
    /// Writes a text, and gives the box around it.
    pub fn words(&mut self, colour: u32, text: &str, at: Point, angle: f64, style: &TextStyle) -> Option<Solid> {
        // shortcut: whatever font its style asks for is not looked at, load it once the model carries its outlines
        let (w, h) = (style.size.0.abs(), style.size.1.abs());
        let usual = if style.bold { w / 5 } else { PEN };
        let style = TextStyle {
            size: (w, h),
            thickness: Some(style.thickness.filter(|&t| t > 1).unwrap_or(usual)),
            ..style.clone()
        };
        let set = match self.lettering {
            Lettering::Plex => letters::set(text, &style),
            Lettering::KiCad => letters::set_in_strokes(text, &style),
        }?;
        let place = |[x, y]: [f64; 2]| Point::new(x.round() as Nm, y.round() as Nm).rotated(angle) + at;
        if self.printed.is_some() {
            self.print_words(colour, text, &style, at, angle, &set);
        }
        let ([left, top], [right, bottom]) = (set.min, set.max);
        let area = Solid::Box {
            c: place([(left + right) / 2.0, (top + bottom) / 2.0]),
            half: ((right - left) / 2.0, (bottom - top) / 2.0),
            r: 0.0,
            angle,
        };
        if !set.letters.is_empty() {
            self.letters(colour, h, &set, place, area.bounds());
        }
        let line = |line: &letters::Line| Solid::Line {
            a: place(line.from),
            b: place(line.to),
            r: line.pen / 2.0,
        };
        let lines: Vec<_> = set.lines.iter().map(line).collect();
        self.add(Level::Letters, LETTER, colour, h, &lines);
        Some(area)
    }
}

/// The usual style of letters this high.
pub fn plain(size: Nm, h: HAlign, v: VAlign) -> TextStyle {
    TextStyle {
        size: (size, size),
        thickness: Some(PEN),
        bold: false,
        italic: false,
        mirrored: false,
        h,
        v,
        face: None,
    }
}

/// Text inside a box, broken into lines that fit.
pub fn boxed(p: &mut Painter, colour: u32, words: &str, t: &SchText, area: Rect, margin: Nm) {
    let upright = t.angle.rem_euclid(180.0) == 90.0;
    let size = area.max - area.min;
    let room = if upright { size.y } else { size.x } - 2 * margin - ecad_text::pen(&t.style);
    let (l, r, top, bottom) = (
        area.min.x + margin,
        area.max.x - margin,
        area.min.y + margin,
        area.max.y - margin,
    );
    let mid = Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y));
    let at = if upright {
        let y = match t.style.h {
            HAlign::Left => bottom,
            HAlign::Centre => mid.y,
            HAlign::Right => top,
        };
        let x = match t.style.v {
            VAlign::Top => l,
            VAlign::Middle => mid.x,
            VAlign::Bottom => r,
        };
        Point::new(x, y)
    } else {
        let x = match t.style.h {
            HAlign::Left => l,
            HAlign::Centre => mid.x,
            HAlign::Right => r,
        };
        let y = match t.style.v {
            VAlign::Top => top,
            VAlign::Middle => mid.y,
            VAlign::Bottom => bottom,
        };
        Point::new(x, y)
    };
    p.words(
        colour,
        &ecad_text::wrap(words, &t.style, room),
        at,
        if upright { 90.0 } else { 0.0 },
        &t.style,
    );
}

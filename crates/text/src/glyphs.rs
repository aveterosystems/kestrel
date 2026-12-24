//! The letters of KiCad's stroke font.
//!
//! Ported from KiCad's common/font/stroke_font.cpp.
//! Copyright (C) 2012 Torsten Hueter, torstenhtr <at> gmx.de
//! Copyright (C) 2013 CERN
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::sync::{LazyLock, OnceLock};

static FONT: &str = include_str!("newstroke.txt");

/// A letter whose size is 1, with its baseline at y = 0 and y pointing down.
#[derive(Debug, Default)]
pub struct Glyph {
    /// How far on the next letter starts.
    pub width: f64,
    /// A stroke with one point is a dot.
    pub strokes: Vec<Vec<[f64; 2]>>,
}

static LINES: LazyLock<Vec<(&str, OnceLock<Glyph>)>> = LazyLock::new(|| {
    let data = FONT.split_once("\n\n").map_or("", |(_, d)| d);
    data.lines().map(|l| (l, OnceLock::new())).collect()
});

/// The letter for a character, or a question mark when the font does not have it.
pub fn glyph(c: char) -> &'static Glyph {
    static NONE: Glyph = Glyph {
        width: 0.0,
        strokes: vec![],
    };
    find(c).or_else(|| find('?')).unwrap_or(&NONE)
}

/// The first character of a text that the font does not have.
pub fn missing(text: &str) -> Option<char> {
    text.chars().find(|&c| c >= ' ' && find(c).is_none())
}

fn find(c: char) -> Option<&'static Glyph> {
    let (line, cell) = LINES.get((c as usize).checked_sub(' ' as usize)?)?;
    Some(cell.get_or_init(|| parse(line)))
}

fn parse(line: &str) -> Glyph {
    let value = |b: u8| f64::from(b) - f64::from(b'R');
    let mut pairs = line.as_bytes().as_chunks::<2>().0.iter();
    let Some(first) = pairs.next() else {
        return Glyph::default();
    };
    let start = value(first[0]) / 21.0;
    let mut strokes = vec![vec![]];
    for pair in pairs {
        if pair == b" R" {
            strokes.push(vec![]);
        } else if let Some(stroke) = strokes.last_mut() {
            stroke.push([value(pair[0]) / 21.0 - start, (value(pair[1]) - 8.0) / 21.0]);
        }
    }
    strokes.retain(|s| !s.is_empty());
    Glyph {
        width: value(first[1]) / 21.0 - start,
        strokes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_is_whole() {
        assert_eq!(LINES.len(), 65487);
        // "JZ" is the space: from -8 to 8.
        assert!((glyph(' ').width - 16.0 / 21.0).abs() < 1e-9);
        let h = glyph('H');
        assert_eq!(h.strokes.len(), 3);
        let top = h.strokes.iter().flatten().map(|p| p[1]).fold(0.0, f64::min);
        assert!((top + 20.0 / 21.0).abs() < 1e-9, "{top}");
    }

    #[test]
    fn characters_the_font_lacks_are_found_and_become_question_marks() {
        assert_eq!(missing("5 kΩ ±1%\tµ"), None);
        assert_eq!(missing("ok 😀"), Some('😀'));
        assert!(std::ptr::eq(glyph('😀'), glyph('?')));
    }
}

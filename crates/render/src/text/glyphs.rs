//! The letters of the stroke font.

use std::sync::{LazyLock, OnceLock};

static FONT: &str = include_str!("newstroke.txt");

/// A letter whose size is 1, with its baseline at y = 0 and y pointing down.
#[derive(Debug, Default)]
pub(crate) struct Glyph {
    pub width: f64,
    pub strokes: Vec<Vec<[f64; 2]>>,
}

pub(super) static LINES: LazyLock<Vec<(&str, OnceLock<Glyph>)>> = LazyLock::new(|| {
    let data = FONT.split_once("\n\n").map_or("", |(_, d)| d);
    data.lines().map(|l| (l, OnceLock::new())).collect()
});

/// Where the glyph of a character sits in the font. Unknown ones become a question mark.
pub(crate) fn glyph_index(c: char) -> usize {
    let i = (c as usize).wrapping_sub(' ' as usize);
    if i < LINES.len() {
        i
    } else {
        '?' as usize - ' ' as usize
    }
}

pub(crate) fn glyph(index: usize) -> &'static Glyph {
    static NONE: Glyph = Glyph {
        width: 0.0,
        strokes: vec![],
    };
    let Some((line, cell)) = LINES.get(index) else {
        return &NONE;
    };
    cell.get_or_init(|| {
        let value = |b: u8| b as f64 - b'R' as f64;
        let mut pairs = line.as_bytes().as_chunks::<2>().0.iter();
        let Some(first) = pairs.next() else {
            return Glyph::default();
        };
        let start = value(first[0]) / 21.0;
        let mut strokes = vec![vec![]];
        for p in pairs {
            if p == b" R" {
                strokes.push(vec![]);
            } else if let Some(s) = strokes.last_mut() {
                s.push([value(p[0]) / 21.0 - start, (value(p[1]) - 8.0) / 21.0]);
            }
        }
        strokes.retain(|s| !s.is_empty());
        Glyph {
            width: value(first[1]) / 21.0 - start,
            strokes,
        }
    })
}

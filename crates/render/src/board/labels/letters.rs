//! A picture of every letter in use, and words set from it.

use std::collections::{BTreeSet, HashMap};

use rayon::prelude::*;

/// Pixels of the letter picture for the height of a letter.
const EM: usize = 40;
/// The furthest distance it holds, as a share of a letter's height.
const SPREAD: f64 = 0.35;
/// Room left of a letter and above its baseline, and the whole height, in the same share.
const LEFT: f64 = 0.35;
const UP: f64 = 1.4;
const TALL: f64 = 2.05;
/// Width of the picture in pixels.
const SIDE: usize = 1024;

/// A word ready to set: each letter's box and place, in letter heights.
#[derive(Clone, Debug, Default)]
pub(super) struct Word {
    pub letters: Vec<([u16; 4], f32)>,
    /// Bars over parts of it.
    pub bars: Vec<(f32, f32)>,
    pub width: f32,
}

impl Word {
    /// Adds another behind it.
    pub fn then(mut self, next: &Self) -> Self {
        let by = self.width;
        self.letters
            .extend(next.letters.iter().map(|&(cell, x)| (cell, x + by)));
        self.bars
            .extend(next.bars.iter().map(|&(from, to)| (from + by, to + by)));
        self.width += next.width;
        self
    }
}

/// Where each letter is in the picture: left, top, width and height.
pub(super) struct Letters {
    cells: HashMap<char, [u16; 4]>,
}

impl Letters {
    /// Sets a name in letters, with bars over what is written as `~{…}`.
    pub fn set(&self, name: &str) -> Word {
        let mut out = Word::default();
        let mut bar = None;
        let mut rest = name.chars().peekable();
        while let Some(c) = rest.next() {
            if matches!(c, '~' | '_' | '^') && rest.peek() == Some(&'{') {
                rest.next();
                if c == '~' {
                    bar = Some(out.width);
                }
                continue;
            }
            if c == '}' {
                out.bars.extend(bar.take().map(|from| (from, out.width)));
                continue;
            }
            if let Some(&cell) = self.cells.get(&c) {
                out.letters.push((cell, out.width));
            }
            out.width += ecad_text::glyph(c).width as f32;
        }
        out.bars.extend(bar.map(|from| (from, out.width)));
        out
    }
}

/// Draws each letter's distances into one picture, and gives that with its size.
pub(super) fn letters(used: BTreeSet<char>) -> (Letters, Vec<u8>, [u32; 2]) {
    let (cells, high) = places(used);
    let mut picture = vec![0u8; SIDE * high];
    let drawn: Vec<_> = cells
        .par_iter()
        .map(|(&c, &[x, y, w, h])| ([x, y, w].map(usize::from), distances(c, w.into(), h.into())))
        .collect();
    for ([x, y, w], pixels) in drawn {
        for (i, row) in pixels.chunks(w).enumerate() {
            let at = (y + i) * SIDE + x;
            picture[at..at + w].copy_from_slice(row);
        }
    }
    (Letters { cells }, picture, [SIDE as u32, high as u32])
}

/// Puts letters next to each other in rows, and says how high all of them are.
fn places(used: BTreeSet<char>) -> (HashMap<char, [u16; 4]>, usize) {
    let tall = (TALL * EM as f64).ceil() as usize;
    let (mut x, mut y) = (0, 0);
    let mut cells = HashMap::new();
    for c in used {
        let width = ecad_text::glyph(c).width + 2.0 * LEFT;
        let wide = (width * EM as f64).ceil().max(1.0) as usize;
        if x + wide > SIDE {
            (x, y) = (0, y + tall);
        }
        // shortcut: room for about 2,000 different letters, and the rest are left blank; use a second picture if a board needs them
        if y + tall > 4 * SIDE {
            break;
        }
        cells.insert(c, [x as u16, y as u16, wide as u16, tall as u16]);
        x += wide;
    }
    (cells, y + tall)
}

/// How far each pixel is from the strokes of a letter, brightest on them.
fn distances(c: char, wide: usize, high: usize) -> Vec<u8> {
    let strokes = &ecad_text::glyph(c).strokes;
    let lines: Vec<_> = ecad_text::segments(strokes).collect();
    let place = |v: usize| (v as f64 + 0.5) / EM as f64;
    let pixels = (0..high).flat_map(|y| (0..wide).map(move |x| (x, y)));
    pixels
        .map(|(x, y)| {
            let p = [place(x) - LEFT, place(y) - UP];
            let near = lines
                .iter()
                .map(|&(a, b)| line_distance(p, a, b))
                .fold(SPREAD, f64::min);
            ((1.0 - near / SPREAD) * 255.0) as u8
        })
        .collect()
}

fn line_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let len = d[0] * d[0] + d[1] * d[1];
    let t = if len == 0.0 {
        0.0
    } else {
        ((q[0] * d[0] + q[1] * d[1]) / len).clamp(0.0, 1.0)
    };
    (q[0] - t * d[0]).hypot(q[1] - t * d[1])
}

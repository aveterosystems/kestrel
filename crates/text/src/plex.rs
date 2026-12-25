//! The letters of IBM Plex Sans Condensed as outlines, for texts that are only ever looked at.

use std::{collections::HashMap, sync::LazyLock};

use ttf_parser::{Face, GlyphId, OutlineBuilder};

pub const REGULAR: &[u8] = include_bytes!("../fonts/IBMPlexSansCondensed-Regular.ttf");
pub const SEMIBOLD: &[u8] = include_bytes!("../fonts/IBMPlexSansCondensed-SemiBold.ttf");

/// Units to the size of a letter. All measures here are in them, with the baseline at 0 and y pointing up.
pub const EM: f64 = 1000.0;

/// One of the two weights.
#[derive(Debug, Default)]
pub struct Weight {
    pub letters: Vec<Letter>,
    /// Which letter stands for a character.
    places: HashMap<char, u32>,
    /// How high capitals are.
    pub capital: f64,
    /// How thick a level line is, such as that of a hyphen.
    pub line: f64,
}

/// The shape of a letter.
#[derive(Debug, Default)]
pub struct Letter {
    /// Its number in the font file, for a PDF that embeds the font.
    pub glyph: u16,
    /// How far on the next letter starts.
    pub advance: f64,
    /// Its outline as curves from a point past another to a third. Straight sides are curves too.
    pub curves: Vec<[[f64; 2]; 3]>,
    /// The corners of the box around it. Both are zero for a space.
    pub min: [f64; 2],
    pub max: [f64; 2],
}

/// The regular weight or, for bold texts, the semi-bold one.
pub fn weight(bold: bool) -> &'static Weight {
    static ALL: LazyLock<[Weight; 2]> = LazyLock::new(|| [REGULAR, SEMIBOLD].map(read));
    &ALL[usize::from(bold)]
}

impl Weight {
    /// The place of a character's letter in the list, if the font has it.
    pub fn place(&self, c: char) -> Option<u32> {
        // The font has these only as signs for units, which look the same.
        let c = match c {
            'Ω' => '\u{2126}',
            'μ' => 'µ',
            'Δ' => '∆',
            c => c,
        };
        self.places.get(&c).copied()
    }

    /// The letter for a character, if the font has it.
    pub fn letter(&self, c: char) -> Option<&Letter> {
        self.letters.get(self.place(c)? as usize)
    }
}

fn read(font: &[u8]) -> Weight {
    let mut out = Weight::default();
    // The fonts are part of the program, and a test reads them.
    let Ok(face) = Face::parse(font, 0) else {
        return out;
    };
    let tables = face.tables().cmap.into_iter().flat_map(|cmap| cmap.subtables);
    let mut chars = vec![];
    tables.filter(|table| table.is_unicode()).for_each(|table| {
        table.codepoints(|code| chars.extend(char::from_u32(code).zip(table.glyph_index(code))));
    });
    let mut known: HashMap<GlyphId, u32> = HashMap::new();
    for (c, glyph) in chars {
        let place = *known.entry(glyph).or_insert_with(|| {
            out.letters.push(outline(&face, glyph));
            out.letters.len() as u32 - 1
        });
        out.places.insert(c, place);
    }
    out.capital = out.letter('H').map_or(0.0, |h| h.max[1]);
    out.line = out.letter('-').map_or(0.0, |h| h.max[1] - h.min[1]);
    out
}

fn outline(face: &Face, glyph: GlyphId) -> Letter {
    let mut pen = Pen::default();
    let area = face.outline_glyph(glyph, &mut pen);
    let corner = |x: i16, y: i16| [f64::from(x), f64::from(y)];
    Letter {
        glyph: glyph.0,
        advance: f64::from(face.glyph_hor_advance(glyph).unwrap_or(0)),
        curves: pen.curves,
        min: area.map_or([0.0; 2], |r| corner(r.x_min, r.y_min)),
        max: area.map_or([0.0; 2], |r| corner(r.x_max, r.y_max)),
    }
}

/// Follows an outline.
#[derive(Default)]
struct Pen {
    curves: Vec<[[f64; 2]; 3]>,
    start: [f64; 2],
    at: [f64; 2],
}

impl Pen {
    fn go(&mut self, past: [f64; 2], to: [f64; 2]) {
        self.curves.push([self.at, past, to]);
        self.at = to;
    }

    fn straight(&mut self, to: [f64; 2]) {
        if to != self.at {
            self.go([0, 1].map(|i| self.at[i].midpoint(to[i])), to);
        }
    }
}

fn point(x: f32, y: f32) -> [f64; 2] {
    [f64::from(x), f64::from(y)]
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        (self.start, self.at) = (point(x, y), point(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.straight(point(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.go(point(x1, y1), point(x, y));
    }

    /// Fonts of this kind have none of these, so one becomes the curve closest to it.
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, to) = (point(x1, y1), point(x2, y2), point(x, y));
        let past = [0, 1].map(|i| (3.0 * (a[i] + b[i]) - self.at[i] - to[i]) / 4.0);
        self.go(past, to);
    }

    fn close(&mut self) {
        self.straight(self.start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_are_whole() {
        for bold in [false, true] {
            let font = weight(bold);
            assert_eq!(font.letters.len(), 604);
            assert_eq!(font.capital, 698.0);
            assert!(font.line > 70.0 && font.line < 130.0);
            let printed = "0123456789ABCXYZabcxyz~!@#$%^&*()_+-=[]{}|;:'\",./<>?ΩμµΔ°±×→≤";
            assert!(
                printed
                    .chars()
                    .all(|c| font.letter(c).is_some_and(|l| !l.curves.is_empty()))
            );
            assert!(font.letter(' ').is_some_and(|l| l.advance > 0.0 && l.curves.is_empty()));
            assert!(font.letter('⏚').is_none());
        }
        assert_eq!(Face::parse(REGULAR, 0).unwrap().units_per_em(), EM as u16);
        assert!(weight(true).line > weight(false).line);
    }

    #[test]
    fn outlines_are_closed() {
        for letter in weight(false).letters.iter().chain(&weight(true).letters) {
            // Every place a curve starts at is one where another ends.
            let sum = |end: usize| {
                letter
                    .curves
                    .iter()
                    .fold([0.0; 2], |s, c| [s[0] + c[end][0], s[1] + c[end][1]])
            };
            assert_eq!(sum(0), sum(2));
        }
    }
}

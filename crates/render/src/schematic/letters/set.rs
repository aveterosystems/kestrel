//! Where each letter of a text goes, and what is drawn with a pen after all.

use ecad_model::TextStyle;
use ecad_text::{
    Mark, TILT,
    plex::{EM, Weight, weight},
};

/// How far below the baseline KiCad's capitals stand, for a size of 1. They are as high as their size.
const BELOW: f64 = 1.0 / 21.0;

/// Letters with more strokes than this, such as Chinese ones, get a finer pen, or they would become blots.
const MANY: usize = 8;

/// A letter of the font, around the text's own anchor.
#[derive(Clone, Debug)]
pub struct Placed {
    /// The character it stands for.
    pub letter: char,
    /// Its place among the packed letters.
    pub number: u32,
    /// Where it starts on the baseline.
    pub at: [f64; 2],
    /// The width and height that the size of the font stands for.
    pub em: [f64; 2],
}

/// Something drawn with a pen.
pub struct Line {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub pen: f64,
}

/// A text in this font.
pub struct Set {
    pub letters: Vec<Placed>,
    /// Spaces, which are not drawn but tell a reader of a PDF where words end.
    pub spaces: Vec<Placed>,
    /// Bars, and letters that the font does not have.
    pub lines: Vec<Line>,
    /// How far letters lean for each step up.
    pub lean: f64,
    /// The corners of the box around all of it.
    pub min: [f64; 2],
    pub max: [f64; 2],
}

/// Puts a text where KiCad has it. Its capitals reach as far up and down as what KiCad's pen draws, and no line gets
/// wider. `None` when nothing is to be seen.
pub fn set(text: &str, style: &TextStyle) -> Option<Set> {
    let font = weight(style.bold);
    let first = if style.bold {
        weight(false).letters.len() as u32
    } else {
        0
    };
    let height = style.size.1 as f64;
    let kicad_pen = ecad_text::pen(style) as f64;
    let capital = height + kicad_pen;
    let em = capital / font.capital * EM;
    let pen = font.line / EM * em;
    // KiCad's letters stand in for those the font does not have, with a pen that suits the others.
    let other = capital - pen;
    let advance = |c: char| match known(font, c) {
        Some(place) => font.letters[place as usize].advance / EM * em / height,
        None => ecad_text::glyph(c).width * other / height,
    };
    let mut out = Set::new(style);
    for mark in ecad_text::marks(text, style, &advance) {
        match mark {
            Mark::Letter { letter, at, size } => {
                let part = [size[0] / height, size[1] / height];
                let foot = at[1] + BELOW * size[1] + kicad_pen / 2.0;
                match known(font, letter) {
                    Some(place) => out.letter(
                        font,
                        letter,
                        [first + place, place],
                        [at[0], foot],
                        part.map(|p| p * em),
                    ),
                    None => {
                        let size = part.map(|p| p * other);
                        let at = [at[0], foot - pen / 2.0 - BELOW * size[1]];
                        let strokes = ecad_text::letter_strokes(letter, at, size, style.italic);
                        let strokes: Vec<_> = strokes.collect();
                        out.lines(&strokes, if strokes.len() > MANY { pen / 2.0 } else { pen });
                    }
                }
            }
            Mark::Bar(from, to) => {
                // As far up as KiCad's, but finer over bold letters, which are so high that it would touch them.
                let bar = if style.bold { pen / 2.0 } else { pen };
                let up = (kicad_pen - bar) / 2.0;
                out.lines(&[vec![[from[0], from[1] - up], [to[0], to[1] - up]]], bar);
            }
        }
    }
    (out.min[0] <= out.max[0]).then_some(out)
}

/// The same as KiCad draws it, with a pen alone.
pub fn set_in_strokes(text: &str, style: &TextStyle) -> Option<Set> {
    let mut out = Set::new(style);
    out.lines(&ecad_text::strokes(text, style), ecad_text::pen(style) as f64);
    (!out.lines.is_empty()).then_some(out)
}

/// Which letter to draw for a character. What neither font has is a question mark, as in KiCad.
fn known(font: &Weight, c: char) -> Option<u32> {
    let lost = || ecad_text::missing(c.encode_utf8(&mut [0; 4])).and_then(|_| font.place('?'));
    font.place(c).or_else(lost)
}

impl Set {
    fn new(style: &TextStyle) -> Self {
        Self {
            letters: vec![],
            spaces: vec![],
            lines: vec![],
            lean: if style.italic { TILT } else { 0.0 },
            min: [f64::MAX; 2],
            max: [f64::MIN; 2],
        }
    }

    /// `numbers` are its place among the packed letters and in the font.
    fn letter(&mut self, font: &Weight, letter: char, [number, place]: [u32; 2], at: [f64; 2], em: [f64; 2]) {
        let placed = Placed { letter, number, at, em };
        let shape = &font.letters[place as usize];
        if shape.curves.is_empty() {
            return self.spaces.push(placed);
        }
        for y in [shape.min[1], shape.max[1]].map(|y| y / EM * em[1]) {
            for x in [shape.min[0], shape.max[0]].map(|x| x / EM * em[0]) {
                self.reach([at[0] + x + self.lean * y, at[1] - y], 0.0);
            }
        }
        self.letters.push(placed);
    }

    fn lines(&mut self, strokes: &[ecad_text::Stroke], pen: f64) {
        for (from, to) in ecad_text::segments(strokes) {
            [from, to].into_iter().for_each(|p| self.reach(p, pen / 2.0));
            self.lines.push(Line { from, to, pen });
        }
    }

    fn reach(&mut self, p: [f64; 2], r: f64) {
        for i in 0..2 {
            self.min[i] = self.min[i].min(p[i] - r);
            self.max[i] = self.max[i].max(p[i] + r);
        }
    }
}

//! Texts of a sheet as real text of the PDF: the letters of IBM Plex Sans Condensed where the screen has them, so that
//! the words can be found, copied and read aloud.

use ecad_render::{Colour, Placed, PrintedText};
use ecad_text::plex::{EM, REGULAR, SEMIBOLD, weight};
use krilla::{
    geom::{Point, Transform},
    num::NormalizedF32,
    surface::Surface,
    text::{Font, GlyphId, KrillaGlyph},
};

use crate::{ink::fill, shapes::POINTS};

/// Both weights of the font, which the PDF takes in once.
pub(crate) struct Fonts {
    regular: Option<Font>,
    bold: Option<Font>,
}

impl Fonts {
    pub(crate) fn new() -> Self {
        Self {
            regular: Font::new(REGULAR.into(), 0),
            bold: Font::new(SEMIBOLD.into(), 0),
        }
    }
}

/// Writes a text. A hidden one is drawn in KiCad's strokes, so its letters are there but not seen.
pub(crate) fn write(surface: &mut Surface, text: &PrintedText, colour: Colour, fonts: &Fonts) {
    let Some(font) = (if text.bold { &fonts.bold } else { &fonts.regular }) else {
        return;
    };
    let mut fill = fill(colour);
    if text.hidden {
        fill.opacity = NormalizedF32::ZERO;
    }
    surface.set_stroke(None);
    surface.set_fill(Some(fill));
    let [[xx, xy], [yx, yy]] = text.axes.map(|axis| axis.map(|v| v as f32));
    let (x, y) = (text.origin.x as f64 * POINTS, text.origin.y as f64 * POINTS);
    surface.push_transform(&Transform::from_row(xx, xy, yx, yy, x as f32, y as f32));
    for run in runs(&text.letters) {
        let first = &run[0];
        let size = first.em[1] * POINTS;
        let wide = first.em[0] / first.em[1];
        // Each run leans from its own baseline, and is as much narrower as the screen has it.
        let (x, y) = ((first.at[0] * POINTS) as f32, (first.at[1] * POINTS) as f32);
        let place = Transform::from_row(wide as f32, 0.0, -text.lean as f32, 1.0, x, y);
        let (words, glyphs) = glyphs(run, text.bold);
        surface.push_transform(&place);
        surface.draw_glyphs(
            Point::from_xy(0.0, 0.0),
            &glyphs,
            font.clone(),
            &words,
            size as f32,
            false,
        );
        surface.pop();
    }
    surface.pop();
}

/// Letters that share a baseline and a size, which the PDF can write as one piece.
fn runs(letters: &[Placed]) -> impl Iterator<Item = &[Placed]> {
    letters.chunk_by(|a, b| a.at[1] == b.at[1] && a.em == b.em)
}

/// The glyphs of a run with the words they stand for.
fn glyphs(run: &[Placed], bold: bool) -> (String, Vec<KrillaGlyph>) {
    let font = weight(bold);
    // Bold letters are packed after all the regular ones.
    let first = if bold { weight(false).letters.len() as u32 } else { 0 };
    let mut words = String::new();
    let mut glyphs = vec![];
    for (i, letter) in run.iter().enumerate() {
        let shape = font.letters.get(letter.number.saturating_sub(first) as usize);
        let glyph = shape.map_or(0, |shape| shape.glyph);
        let to_next = run.get(i + 1).map_or_else(
            || shape.map_or(0.0, |shape| shape.advance / EM),
            |next| (next.at[0] - letter.at[0]) / letter.em[0],
        );
        let from = words.len();
        words.push(letter.letter);
        glyphs.push(KrillaGlyph::new(
            GlyphId::new(u32::from(glyph)),
            to_next as f32,
            0.0,
            0.0,
            0.0,
            from..words.len(),
            None,
        ));
    }
    (words, glyphs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(letter: char, number: u32, x: f64) -> Placed {
        Placed {
            letter,
            number,
            at: [x, 0.0],
            em: [800.0, 1000.0],
        }
    }

    #[test]
    fn glyphs_are_those_of_the_font_and_go_as_far_as_the_screen_has_them() {
        let font = weight(false);
        let place = |c| font.place(c).unwrap();
        let run = [placed('A', place('A'), 0.0), placed(' ', place(' '), 400.0)];
        let (words, glyphs) = glyphs(&run, false);
        assert_eq!(words, "A ");
        assert_eq!(glyphs[0].glyph_id.to_u32(), u32::from(font.letter('A').unwrap().glyph));
        assert_eq!(glyphs[0].x_advance, 0.5);
        assert_eq!(glyphs[1].text_range, 1..2);
    }

    #[test]
    fn a_new_line_or_size_starts_a_run() {
        let mut lower = placed('b', 0, 0.0);
        lower.at[1] = 2000.0;
        let small = Placed {
            em: [400.0, 500.0],
            ..placed('c', 0, 900.0)
        };
        let letters = [placed('a', 0, 0.0), placed('a', 0, 500.0), lower, small];
        assert_eq!(runs(&letters).map(<[Placed]>::len).collect::<Vec<_>>(), [2, 1, 1]);
    }
}

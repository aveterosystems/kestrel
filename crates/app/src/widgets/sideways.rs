//! Words that run up or down the edge of the window. GPUI sets text only level, so these are drawn from the outlines of
//! their letters.

use std::fmt::Write;

use gpui::{Canvas, Styled, TransformationMatrix, canvas, px};
use ttf_parser::{Face, OutlineBuilder};

use crate::fonts::MEDIUM;

/// How large the letters are, and how wide the line they stand on.
const SIZE: f32 = 12.;
const LINE: f32 = 16.;

/// Words turned by a quarter, read from the top down or from the bottom up.
pub(crate) fn sideways(words: &str, up: bool) -> Canvas<()> {
    let (letters, long) = outlines(words);
    let turn = match up {
        true => format!("translate({LINE} {long}) rotate(-90) translate(0 {})", -LINE),
        false => format!("translate({LINE} 0) rotate(90)"),
    };
    let whole = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {LINE} {long}"><path fill="#000" transform="{turn}" d="{letters}"/></svg>"##
    );
    let key = format!("{words} {}", if up { "up" } else { "down" });
    canvas(
        |_, _, _| {},
        move |b, (), window, cx| {
            let ink = window.text_style().color;
            // The outlines are of our own font, so words that fail to draw are only missing from the picture.
            let _ = window.paint_svg(
                b,
                key.into(),
                Some(whole.as_bytes()),
                TransformationMatrix::unit(),
                ink,
                cx,
            );
        },
    )
    .w(px(LINE))
    .h(px(long))
    .flex_none()
}

/// The outlines of a line of words as an SVG path, and how long the line is.
fn outlines(words: &str) -> (String, f32) {
    let Ok(face) = Face::parse(MEDIUM, 0) else {
        return (String::new(), 0.);
    };
    let scale = SIZE / f32::from(face.units_per_em());
    // Half the height of the capitals above and below the middle of the line.
    let capitals = f32::from(face.capital_height().unwrap_or(0)) * scale;
    let mut pen = Pen {
        path: String::new(),
        scale,
        x: 0.,
        y: (LINE + capitals) / 2.,
    };
    for letter in words.chars() {
        let glyph = face.glyph_index(letter).unwrap_or_default();
        face.outline_glyph(glyph, &mut pen);
        pen.x += f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * scale;
    }
    (pen.path, pen.x.ceil())
}

/// Writes outlines as an SVG path, whose y runs down where that of the font runs up.
struct Pen {
    path: String,
    scale: f32,
    /// Where the letter begins, on the line it stands on.
    x: f32,
    y: f32,
}

impl Pen {
    fn put(&mut self, command: char, points: &[(f32, f32)]) {
        self.path.push(command);
        for (x, y) in points {
            // Writing to a string never fails.
            let _ = write!(
                self.path,
                "{:.3} {:.3} ",
                self.x + x * self.scale,
                self.y - y * self.scale
            );
        }
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put('M', &[(x, y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.put('L', &[(x, y)]);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.put('Q', &[(x1, y1), (x, y)]);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.put('C', &[(x1, y1), (x2, y2), (x, y)]);
    }

    fn close(&mut self) {
        self.path.push('Z');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_longer_word_makes_a_longer_line_and_every_letter_is_drawn() {
        let (none, nothing) = outlines("");
        assert!(none.is_empty() && nothing == 0.);
        let (design, short) = outlines("Design");
        let (_, long) = outlines("Properties");
        assert!(long > short && short > 3. * SIZE, "{short} {long}");
        // The i has a dot, and the D, e, g and the rest have at least one outline each.
        assert!(design.matches('Z').count() >= 7, "{design}");
    }

    #[test]
    fn letters_stay_on_their_line() {
        let (path, long) = outlines("Bill of materials");
        let numbers: Vec<f32> = path
            .split(|c: char| c.is_ascii_alphabetic() || c == ' ')
            .filter_map(|n| n.parse().ok())
            .collect();
        for point in numbers.chunks(2) {
            assert!(
                (-0.5..=long + 0.5).contains(&point[0]) && (0. ..=LINE).contains(&point[1]),
                "{point:?}"
            );
        }
    }
}

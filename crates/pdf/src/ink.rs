//! Drawing shapes on a page in a colour.

use ecad_render::Colour;
use krilla::{
    color::rgb,
    num::NormalizedF32,
    paint::{Fill, FillRule, LineCap, LineJoin, Stroke},
    surface::Surface,
};

use crate::shapes::Shape;

/// Draws a shape in a colour whose fourth part is how strong it is.
pub(crate) fn draw(surface: &mut Surface, shape: &Shape, colour: Colour) {
    match shape {
        Shape::Fill(path) => {
            surface.set_stroke(None);
            surface.set_fill(Some(fill(colour)));
            surface.draw_path(path);
        }
        Shape::Stroke(path, width, filled) => {
            surface.set_fill(filled.then(|| fill(colour)));
            surface.set_stroke(Some(Stroke {
                paint: paint(colour).into(),
                width: *width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                opacity: strength(colour),
                ..Stroke::default()
            }));
            surface.draw_path(path);
        }
    }
}

/// A fill in a colour. Holes are rings inside others, whichever way they go round.
pub(crate) fn fill(colour: Colour) -> Fill {
    Fill {
        paint: paint(colour).into(),
        opacity: strength(colour),
        rule: FillRule::EvenOdd,
    }
}

fn paint([r, g, b, _]: Colour) -> rgb::Color {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    rgb::Color::new(byte(r), byte(g), byte(b))
}

fn strength(colour: Colour) -> NormalizedF32 {
    NormalizedF32::new(colour[3].clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE)
}

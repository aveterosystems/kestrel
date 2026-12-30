//! The small drawings beside settings. Each is made from the values as they are now, so it follows what is chosen or
//! typed. They are drawn on a field of 320 by 180.
//!
//! - this file: what a drawing is made of; `outline`: reading a line or shape that is written as an SVG path
//! - `paint`: putting it in the window, with boxes on it to type in
//! - `inks`: its colours, which are those of the board and the sheets
//! - `general`, `window`, `schematic`, `board`, `routing`, `pointing`: those of the settings with these names; `nets`:
//!   how nets are coloured; `classes`, `limits`, `checks`: those of the board's own pages; `marks`: a small
//!   one for each kind of finding

mod board;
mod checks;
mod classes;
mod general;
mod inks;
mod limits;
mod marks;
mod nets;
mod outline;
mod paint;
mod pointing;
mod routing;
mod schematic;
#[cfg(test)]
mod tests;
mod window;

use gpui::{Hsla, SharedString};

pub(crate) use board::*;
pub(crate) use checks::*;
pub(crate) use classes::*;
pub(crate) use general::*;
pub(crate) use inks::Inks;
pub(crate) use limits::*;
pub(crate) use marks::*;
pub(crate) use nets::*;
use outline::Step;
pub(crate) use pointing::*;
pub(crate) use routing::*;
pub(crate) use schematic::*;
pub(crate) use window::*;

/// The field a drawing is on, and the smaller one of a choice that is drawn.
const FIELD: (f32, f32) = (320., 180.);
const TILE: (f32, f32) = (96., 56.);

type At = (f32, f32);

/// A drawing.
pub(crate) struct Figure {
    field: (f32, f32),
    inks: Inks,
    ground: Hsla,
    shapes: Vec<Shape>,
    /// Where the boxes stand in which figures are typed, each with the name of its setting.
    boxes: Vec<(&'static str, At)>,
}

enum Shape {
    Line {
        steps: Vec<Step>,
        wide: f32,
        ink: Hsla,
        dashed: bool,
    },
    Area {
        steps: Vec<Step>,
        ink: Hsla,
    },
    /// A rectangle, or a circle if it is round enough.
    Block {
        from: At,
        size: At,
        round: f32,
        fill: Hsla,
        edge: Option<(f32, Hsla)>,
    },
    Words {
        words: SharedString,
        at: At,
        size: f32,
        ink: Hsla,
        align: Align,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Middle,
    Left,
}

const NONE: Hsla = Hsla {
    h: 0.,
    s: 0.,
    l: 0.,
    a: 0.,
};

impl Figure {
    /// An empty drawing on the ground of the board.
    fn board(inks: &Inks) -> Self {
        Self::on(inks, FIELD, inks.board)
    }

    /// An empty drawing on the ground of a sheet.
    fn sheet(inks: &Inks) -> Self {
        Self::on(inks, FIELD, inks.sheet)
    }

    /// An empty drawing of one choice among others.
    fn tile(inks: &Inks) -> Self {
        Self::on(inks, TILE, inks.board)
    }

    fn on(inks: &Inks, field: At, ground: Hsla) -> Self {
        Self {
            field,
            inks: *inks,
            ground,
            shapes: vec![],
            boxes: vec![],
        }
    }

    /// Makes room for more below.
    fn with_height(mut self, high: f32) -> Self {
        self.field.1 = high;
        self
    }

    /// A line with round ends along an SVG path.
    fn line(self, path: impl AsRef<str>, wide: f32, ink: Hsla) -> Self {
        self.stroke(path.as_ref(), wide, ink, false)
    }

    fn dashes(self, path: impl AsRef<str>, wide: f32, ink: Hsla) -> Self {
        self.stroke(path.as_ref(), wide, ink, true)
    }

    fn stroke(mut self, path: &str, wide: f32, ink: Hsla, dashed: bool) -> Self {
        #[cfg(test)]
        assert!(outline::is_whole(path), "{path}");
        let steps = outline::steps(path);
        self.shapes.push(Shape::Line {
            steps,
            wide,
            ink,
            dashed,
        });
        self
    }

    /// What an SVG path goes round.
    fn area(mut self, path: impl AsRef<str>, ink: Hsla) -> Self {
        #[cfg(test)]
        assert!(outline::is_whole(path.as_ref()), "{}", path.as_ref());
        let steps = outline::steps(path.as_ref());
        self.shapes.push(Shape::Area { steps, ink });
        self
    }

    /// A rectangle by its upper left corner.
    fn block(mut self, from: At, size: At, round: f32, fill: Hsla, edge: Option<(f32, Hsla)>) -> Self {
        self.shapes.push(Shape::Block {
            from,
            size,
            round,
            fill,
            edge,
        });
        self
    }

    /// A pad by its middle.
    fn pad(self, (x, y): At, (wide, high): At, ink: Hsla) -> Self {
        self.block((x - wide / 2., y - high / 2.), (wide, high), 1., ink, None)
    }

    fn disc(self, (x, y): At, radius: f32, ink: Hsla) -> Self {
        self.block((x - radius, y - radius), (radius * 2., radius * 2.), radius, ink, None)
    }

    fn ring(self, (x, y): At, radius: f32, wide: f32, ink: Hsla) -> Self {
        let edge = Some((wide, ink));
        self.block((x - radius, y - radius), (radius * 2., radius * 2.), radius, NONE, edge)
    }

    /// A via by the radius of its ring and of its hole.
    fn via(self, at: At, ring: f32, hole: f32, ink: Hsla) -> Self {
        let inside = self.inks.hole;
        self.disc(at, ring, ink).disc(at, hole, inside)
    }

    /// The body of a symbol or of a part.
    fn body(self, from: At, size: At) -> Self {
        let (fill, edge) = (self.inks.body, (1.5, self.inks.symbol));
        self.block(from, size, 2., fill, Some(edge))
    }

    fn words(self, words: impl Into<SharedString>, at: At) -> Self {
        let ink = self.inks.dim;
        self.written(words, at, 12., ink, Align::Middle)
    }

    /// Words that tell the value as it is now.
    fn figure(self, words: impl Into<SharedString>, at: At) -> Self {
        let ink = self.inks.told;
        self.written(words, at, 13., ink, Align::Middle)
    }

    fn written(mut self, words: impl Into<SharedString>, at: At, size: f32, ink: Hsla, align: Align) -> Self {
        self.shapes.push(Shape::Words {
            words: words.into(),
            at,
            size,
            ink,
            align,
        });
        self
    }

    /// Dots a step apart, as those of a grid are.
    fn grid(mut self, step: f32) -> Self {
        let ink = self.inks.grid;
        let half = if step > 30. { 1.4 } else { 0.9 };
        let (wide, high) = self.field;
        let along = |room: f32| (0..(room / step) as usize).map(move |n| (n as f32 + 0.5) * step);
        for x in along(wide) {
            for y in along(high) {
                self = self.disc((x, y), half, ink);
            }
        }
        self
    }

    /// An arrowed line from one place to another, lit while its setting is pointed at.
    fn dimension(self, key: &'static str, from: At, to: At) -> Self {
        let ink = self.inks.ink_of(key);
        let away = (to.0 - from.0).hypot(to.1 - from.1).max(0.1);
        let along = ((to.0 - from.0) / away * 5., (to.1 - from.1) / away * 5.);
        let aside = (-along.1 * 0.6, along.0 * 0.6);
        // Where there is no room between them, the arrows point at it from outside.
        let inward = if away < 16. { -1. } else { 1. };
        let out = if away < 16. { 2. } else { 0. };
        let head = |(x, y): At, way: f32| {
            let (back_x, back_y) = (x + way * along.0, y + way * along.1);
            format!(
                "M{} {}L{x} {y}L{} {}",
                back_x + aside.0,
                back_y + aside.1,
                back_x - aside.0,
                back_y - aside.1
            )
        };
        let line = format!(
            "M{} {}L{} {}{}{}",
            from.0 - out * along.0,
            from.1 - out * along.1,
            to.0 + out * along.0,
            to.1 + out * along.1,
            head(from, inward),
            head(to, -inward)
        );
        self.line(line, 1.5, ink)
    }

    /// The thin lines from what is measured to where its figure stands.
    fn reach(self, key: &'static str, path: impl AsRef<str>) -> Self {
        let ink = self.inks.ink_of(key).opacity(0.6);
        self.line(path, 1., ink)
    }

    /// A box to type the figure of a setting in, with its middle there.
    fn typed(mut self, key: &'static str, at: At) -> Self {
        self.boxes.push((key, at));
        self
    }

    /// One change after another, for as many as there are.
    fn each<T>(self, all: impl IntoIterator<Item = T>, draw: impl Fn(Self, T) -> Self) -> Self {
        all.into_iter().fold(self, draw)
    }

    fn when(self, is_so: bool, draw: impl FnOnce(Self) -> Self) -> Self {
        if is_so { draw(self) } else { self }
    }
}

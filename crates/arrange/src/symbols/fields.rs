//! Places for the fields of a part that are shown.
//!
//! They follow the habits of KiCad's own "Autoplace fields" (`eeschema/autoplace_fields.cpp`): beside what stands
//! upright, above and below what lies, and on a side of an IC that has no pins. All of them read from the left, as
//! IEC 61082-1 asks of texts in a document.

use std::sync::Arc;

use ecad_model::*;

use super::body::Body;
use super::texts::{SIZE, extent};
use crate::squares::Way;

/// The room between a body and a text beside it.
const BESIDE: Nm = 800_000;

/// What a field of a symbol says.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    pub name: Arc<str>,
    /// Empty where nothing is to be shown.
    pub text: String,
    /// It keeps its letters, wherever it goes.
    pub style: TextStyle,
}

/// Where a field stands, with its middle at this height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldSpot {
    pub at: Point,
    pub h: HAlign,
}

impl FieldSpot {
    pub fn style(&self, letters: &TextStyle) -> TextStyle {
        TextStyle {
            h: self.h,
            v: VAlign::Middle,
            ..letters.clone()
        }
    }

    pub fn room(&self, shown: &Shown) -> Rect {
        extent(&shown.text, self.at, 0.0, &self.style(&shown.style))
    }
}

/// A place for each field that is shown.
pub(crate) type Looks = Vec<Option<FieldSpot>>;

/// The ways to place the fields of a symbol one below the other, the usual one first. The first of `texts` is the
/// reference.
pub(crate) fn looks(body: &Body, texts: &[Shown]) -> Vec<Looks> {
    if texts.iter().all(|t| t.text.is_empty()) {
        return vec![vec![None; texts.len()]];
    }
    let ways = body.ways();
    let has = |way: Way| ways.contains(&way);
    let room = Sides::of(body, texts);
    let is_small = body.pins.len() <= 2;
    let mut all = Vec::new();
    if !has(Way::Right) {
        all.push(room.beside(HAlign::Left));
    }
    if !has(Way::Left) {
        all.push(room.beside(HAlign::Right));
    }
    if is_small && !has(Way::Up) && !has(Way::Down) {
        all.splice(
            0..0,
            [room.around(), room.above(HAlign::Centre), room.below(HAlign::Centre)],
        );
    } else if !has(Way::Up) && !has(Way::Down) {
        all.splice(0..0, [room.above(HAlign::Left), room.below(HAlign::Left)]);
    } else {
        all.push(room.above_right());
        all.push(room.below_right());
        if !has(Way::Up) {
            all.push(room.above(HAlign::Left));
        }
        if !has(Way::Down) {
            all.push(room.below(HAlign::Left));
        }
    }
    let is_shown = |(spot, shown): (FieldSpot, &Shown)| (!shown.text.is_empty()).then_some(spot);
    let all = all.into_iter();
    all.map(|spots| std::iter::zip(spots, texts).map(is_shown).collect())
        .collect()
}

/// The edges of a symbol, by which texts are placed.
struct Sides {
    shapes: Rect,
    middle: Point,
    /// The last upright pin at the top and at the bottom.
    last: [Nm; 2],
    /// How many lines of text there are, and from the middle of one to the next.
    lines: Nm,
    line: Nm,
}

impl Sides {
    fn of(body: &Body, texts: &[Shown]) -> Self {
        let shapes = if body.shapes.is_empty() {
            body.whole()
        } else {
            body.shapes
        };
        let last = [Way::Up, Way::Down].map(|way| {
            let pins = body.pins.iter().filter(|pin| pin.way == way);
            pins.map(|pin| if pin.room.is_empty() { pin.at.x } else { pin.room.max.x })
                .max()
                .unwrap_or(shapes.min.x)
        });
        Self {
            shapes,
            middle: Point::new(shapes.min.x.midpoint(shapes.max.x), shapes.min.y.midpoint(shapes.max.y)),
            last,
            lines: texts.len() as Nm,
            line: texts.iter().map(|t| 2 * t.style.size.1).max().unwrap_or(2 * SIZE),
        }
    }

    fn column(&self, h: HAlign, x: Nm, first: Nm) -> Vec<FieldSpot> {
        let at = |n: Nm| Point::new(x, first + n * self.line);
        (0..self.lines).map(|n| FieldSpot { at: at(n), h }).collect()
    }

    /// One line above the other beside the middle.
    fn beside(&self, h: HAlign) -> Vec<FieldSpot> {
        let x = match h {
            HAlign::Right => self.shapes.min.x - BESIDE,
            _ => self.shapes.max.x + BESIDE,
        };
        self.column(h, x, self.middle.y - self.up() / 2)
    }

    /// The reference above and all others below.
    fn around(&self) -> Vec<FieldSpot> {
        let below = self.shapes.max.y + self.line / 2;
        let mut all = self.column(HAlign::Centre, self.middle.x, below - self.line);
        all[0].at.y = self.shapes.min.y - self.line / 2;
        all
    }

    fn at(&self, h: HAlign) -> Nm {
        if h == HAlign::Centre {
            self.middle.x
        } else {
            self.shapes.min.x
        }
    }

    /// From the first line to the last.
    fn up(&self) -> Nm {
        (self.lines - 1) * self.line
    }

    fn above(&self, h: HAlign) -> Vec<FieldSpot> {
        self.column(h, self.at(h), self.shapes.min.y - self.line / 2 - self.up())
    }

    fn below(&self, h: HAlign) -> Vec<FieldSpot> {
        self.column(h, self.at(h), self.shapes.max.y + self.line / 2)
    }

    fn above_right(&self) -> Vec<FieldSpot> {
        let first = self.shapes.min.y - self.line / 2 - self.up();
        self.column(HAlign::Left, self.last[0] + BESIDE, first)
    }

    fn below_right(&self) -> Vec<FieldSpot> {
        self.column(HAlign::Left, self.last[1] + BESIDE, self.shapes.max.y + self.line / 2)
    }
}

//! Places for the reference and the value of a part.
//!
//! They follow the habits of KiCad's own "Autoplace fields" (`eeschema/autoplace_fields.cpp`): beside what stands
//! upright, above and below what lies, and on a side of an IC that has no pins. All of them read from the left, as
//! IEC 61082-1 asks of texts in a document.

use ecad_model::*;

use super::body::Body;
use super::texts::{SIZE, extent, letters};
use crate::squares::Way;

/// The room between a body and a text beside it.
const BESIDE: Nm = 800_000;
/// From the middle of one line of text to the next.
const LINE: Nm = 2 * SIZE;

/// Where a field stands, with its middle at this height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldSpot {
    pub at: Point,
    pub h: HAlign,
}

impl FieldSpot {
    pub fn style(&self) -> TextStyle {
        letters(SIZE, self.h, VAlign::Middle)
    }

    pub fn room(&self, text: &str) -> Rect {
        extent(text, self.at, 0.0, &self.style())
    }

    pub fn moved(self, by: Point) -> Self {
        Self {
            at: self.at + by,
            ..self
        }
    }
}

/// The reference and the value, as far as they are shown.
pub(crate) type Looks = [Option<FieldSpot>; 2];

/// The ways to place the fields of a symbol, the usual one first. `texts` is empty where nothing is to be shown.
pub(crate) fn looks(body: &Body, texts: [&str; 2]) -> Vec<Looks> {
    if texts.iter().all(|t| t.is_empty()) {
        return vec![[None; 2]];
    }
    let ways = body.ways();
    let has = |way: Way| ways.contains(&way);
    let room = Sides::of(body);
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
    all.into_iter().map(|spots| shown(spots, texts)).collect()
}

/// Leaves out the fields that say nothing, and closes the gap they leave.
fn shown([reference, value]: [FieldSpot; 2], texts: [&str; 2]) -> Looks {
    [
        (!texts[0].is_empty()).then_some(reference),
        (!texts[1].is_empty()).then_some(value),
    ]
}

/// The edges of a symbol, by which texts are placed.
struct Sides {
    shapes: Rect,
    middle: Point,
    /// The last upright pin at the top and at the bottom.
    last: [Nm; 2],
}

impl Sides {
    fn of(body: &Body) -> Self {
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
        }
    }

    fn pair(h: HAlign, x: Nm, first: Nm) -> [FieldSpot; 2] {
        [first, first + LINE].map(|y| FieldSpot {
            at: Point::new(x, y),
            h,
        })
    }

    /// One line above the other beside the middle.
    fn beside(&self, h: HAlign) -> [FieldSpot; 2] {
        let x = match h {
            HAlign::Right => self.shapes.min.x - BESIDE,
            _ => self.shapes.max.x + BESIDE,
        };
        Self::pair(h, x, self.middle.y - LINE / 2)
    }

    /// The reference above and the value below.
    fn around(&self) -> [FieldSpot; 2] {
        let y = [self.shapes.min.y - SIZE, self.shapes.max.y + SIZE];
        y.map(|y| FieldSpot {
            at: Point::new(self.middle.x, y),
            h: HAlign::Centre,
        })
    }

    fn at(&self, h: HAlign) -> Nm {
        if h == HAlign::Centre {
            self.middle.x
        } else {
            self.shapes.min.x
        }
    }

    fn above(&self, h: HAlign) -> [FieldSpot; 2] {
        Self::pair(h, self.at(h), self.shapes.min.y - SIZE - LINE)
    }

    fn below(&self, h: HAlign) -> [FieldSpot; 2] {
        Self::pair(h, self.at(h), self.shapes.max.y + SIZE)
    }

    fn above_right(&self) -> [FieldSpot; 2] {
        Self::pair(HAlign::Left, self.last[0] + BESIDE, self.shapes.min.y - SIZE - LINE)
    }

    fn below_right(&self) -> [FieldSpot; 2] {
        Self::pair(HAlign::Left, self.last[1] + BESIDE, self.shapes.max.y + SIZE)
    }
}

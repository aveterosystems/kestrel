//! Texts of a symbol that would lie on its new body are drawn beside it.
//!
//! A value often stands in the box of a resistor, where a zigzag would run through it.

use std::{collections::HashSet, sync::Arc};

use ecad_model::*;
use ecad_nets::{Item, Page};

use super::{
    matching::Found,
    room::{Room, moved},
};
use crate::{
    geometry::Solid,
    schematic::{
        SheetStyle, draw,
        painter::{MIL, Painter},
    },
};

/// Between a text that was moved and what it stands beside.
const GAP: Nm = 10 * MIL;
/// Between the places where a text is tried, and how many there are each way.
const STEP: Nm = 25 * MIL;
const REACH: Nm = 8;
/// How much further a text goes rather than to the wrong side of its symbol.
const OTHER_SIDE: Nm = 200 * MIL;

/// How far to move texts, each a symbol and a place among its properties.
pub(super) type Shifts = Vec<((usize, usize), Point)>;

/// How far to move the texts on one use of a sheet, whose symbols are in this style already, so that they keep off
/// everything on it. `found` tells of each symbol in its library that got another body.
pub(super) fn make_room(page: &Page, style: &SheetStyle, found: &[Option<Found>]) -> Shifts {
    let redrawn = page.sheet().symbols.iter().enumerate().filter_map(|(i, symbol)| {
        let found = found.get(symbol.def?)?.as_ref()?;
        Some(Drawn::new(page, i, found, style))
    });
    let crowded: Vec<_> = redrawn.filter(|drawn| !drawn.covered.is_empty()).collect();
    if crowded.is_empty() {
        return vec![];
    }
    let mut painter = Painter::new(Point::ZERO, style.lettering);
    draw::sheet(&mut painter, page);
    // None of them stays where it is, so nothing has to make room for them there.
    let leaving: HashSet<Item> = crowded.iter().flat_map(Drawn::leaving).collect();
    painter.hits.retain(|(item, _)| !leaving.contains(item));
    let mut room = Room::new(page, painter.hits);
    crowded.iter().flat_map(|drawn| drawn.shifts(&mut room)).collect()
}

/// The same for one symbol, which only keeps its texts off itself.
pub(super) fn make_own_room(page: &Page, i: usize, style: &SheetStyle, found: &Found) -> Shifts {
    let drawn = Drawn::new(page, i, found, style);
    if drawn.covered.is_empty() {
        return vec![];
    }
    let mut painter = Painter::new(Point::ZERO, style.lettering);
    draw::symbol(&mut painter, page, i);
    painter
        .hits
        .retain(|(item, _)| !drawn.leaving().any(|text| text == *item));
    drawn.shifts(&mut Room::new(page, painter.hits))
}

/// Moves texts on one use of a sheet.
pub(super) fn shift(schematic: &mut Schematic, instance: usize, shifts: &Shifts) {
    if shifts.is_empty() {
        return;
    }
    let sheet = schematic.instances[instance].sheet;
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[sheet]);
    let symbols = Arc::make_mut(&mut sheet.symbols);
    for ((symbol, field), by) in shifts {
        let text = &mut symbols[*symbol].properties[*field].text;
        text.at = text.at + *by;
    }
}

/// A symbol with a new body, as it is on the sheet.
pub(super) struct Drawn {
    /// Its place on the sheet's list of symbols.
    symbol: usize,
    /// All that is drawn of it but its pins and texts.
    whole: Rect,
    /// Its pins lead up and down, so there is room on its left and right.
    is_upright: bool,
    /// Where its reference is, if that is shown.
    reference: Option<(usize, Rect)>,
    /// The texts that lie on its body, by their places among the properties. The reference is the first.
    pub covered: Vec<(usize, Rect)>,
}

impl Drawn {
    pub(super) fn new(page: &Page, i: usize, found: &Found, style: &SheetStyle) -> Self {
        let symbol = &page.sheet().symbols[i];
        let mut painter = Painter::new(symbol.place.at, style.lettering);
        draw::symbol(&mut painter, page, i);
        let hits = std::mem::take(&mut painter.hits);
        let strokes = found.body(style.symbols).iter();
        let body: Vec<Solid> = strokes
            .flat_map(|stroke| draw::shape(&mut painter, &stroke.shape(), |p| symbol.apply(p), 0, 0))
            .collect();
        let of_symbol = hits.iter().filter(|(item, _)| matches!(item, Item::Symbol(_)));
        let texts = hits.iter().filter_map(|(item, solid)| match item {
            Item::Field(_, field) => Some((*field as usize, solid.bounds())),
            _ => None,
        });
        let is_reference = |(field, _): &(usize, Rect)| &*symbol.properties[*field].name == "Reference";
        let is_on_body = |(_, text): &(usize, Rect)| body.iter().any(|solid| solid.touches(text));
        let mut covered: Vec<_> = texts.clone().filter(is_on_body).collect();
        // The others go by where the reference ends up.
        covered.sort_by_key(|text| !is_reference(text));
        let leads_across = found.kind.pins[0].angle.rem_euclid(180.0) == 0.0;
        let is_turned = (symbol.apply(Point::new(1, 0)) - symbol.place.at).y != 0;
        Self {
            symbol: i,
            whole: of_symbol.fold(Rect::EMPTY, |all, (_, solid)| all.union(solid.bounds())),
            is_upright: leads_across == is_turned,
            reference: texts.clone().find(is_reference),
            covered,
        }
    }

    /// The texts that have to move.
    fn leaving(&self) -> impl Iterator<Item = Item> {
        self.covered.iter().map(|(field, _)| self.item(*field))
    }

    /// How far to move each text that lies on the body. They take their new places.
    fn shifts(&self, room: &mut Room) -> Shifts {
        let mut reference = self.reference;
        let mut shifts = vec![];
        for &(field, text) in &self.covered {
            let side = self.side(&text, reference.filter(|own| own.0 != field).map(|own| own.1));
            let by = room.first_free(self.symbol as u32, &text, &self.places(&text, side));
            let by = by.unwrap_or_else(|| self.beyond(&text, side.after, room));
            let now = moved(&text, by);
            room.take(self.item(field), now);
            reference = reference.map(|own| if own.0 == field { (field, now) } else { own });
            shifts.push(((self.symbol, field), by));
        }
        shifts
    }

    fn item(&self, field: usize) -> Item {
        Item::Field(self.symbol as u32, field as u32)
    }

    /// The side of the symbol where a text belongs. One that sits on it goes away from its reference. One that is
    /// beside it already and only reaches too far stays on its own side, as on the other it could be taken for that
    /// of a neighbour.
    fn side(&self, text: &Rect, reference: Option<Rect>) -> Side {
        let middle = |r: &Rect| {
            let (from, to) = self.across(r);
            from.midpoint(to)
        };
        let ((start, end), own) = (self.across(&self.whole), middle(text));
        if own < start || own > end {
            return Side {
                after: own > end,
                penalty: OTHER_SIDE,
            };
        }
        let after = reference.is_some_and(|reference| middle(&reference) > middle(&self.whole));
        Side {
            after: !after,
            penalty: STEP,
        }
    }

    /// How far a text could be moved so that it is beside the symbol, the best first.
    fn places(&self, text: &Rect, side: Side) -> Vec<Point> {
        let mut places = Vec::with_capacity(2 * (REACH + 1) as usize * (2 * REACH + 1) as usize);
        for after in [side.after, !side.after] {
            let first = self.past(text, &self.whole, after);
            let out = if after { STEP } else { -STEP };
            let penalty = if after == side.after { 0 } else { side.penalty };
            for (across, along) in (0..=REACH).flat_map(|across| (-REACH..=REACH).map(move |along| (across, along))) {
                let by = first + self.point(across * out, along * STEP);
                places.push((by.distance(Point::ZERO) as Nm + penalty, by));
            }
        }
        places.sort_unstable_by_key(|place| place.0);
        places.into_iter().map(|place| place.1).collect()
    }

    /// How far to move a text so that it is past all texts on one side, however many there are.
    fn beyond(&self, text: &Rect, after: bool, room: &Room) -> Point {
        let mut by = self.past(text, &self.whole, after);
        // Each step leads past one of them for good.
        while let Some(other) = room.barring(self.symbol as u32, text, by) {
            by = self.past(text, &other, after);
        }
        by
    }

    /// From where to where something reaches, going across the way its pins lead.
    fn across(&self, r: &Rect) -> (Nm, Nm) {
        if self.is_upright {
            (r.min.x, r.max.x)
        } else {
            (r.min.y, r.max.y)
        }
    }

    fn point(&self, across: Nm, along: Nm) -> Point {
        if self.is_upright {
            Point::new(across, along)
        } else {
            Point::new(along, across)
        }
    }

    /// How far to move a text so that it is just past something, to the right of it or below it if `after`.
    fn past(&self, text: &Rect, other: &Rect, after: bool) -> Point {
        let ((from, to), (start, end)) = (self.across(text), self.across(other));
        self.point(if after { end + GAP - from } else { start - GAP - to }, 0)
    }
}

/// Where a text belongs.
#[derive(Clone, Copy)]
struct Side {
    /// To the right of the symbol or below it.
    after: bool,
    /// How much further it goes rather than to the other side.
    penalty: Nm,
}

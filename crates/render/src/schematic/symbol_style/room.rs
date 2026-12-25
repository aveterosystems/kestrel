//! What is on a sheet already, and where among that there is room for a text.

use ecad_model::*;
use ecad_nets::{Item, Page};

use crate::{geometry::Solid, schematic::painter::MIL};

/// Between a text that was moved and anything it stands next to.
const CLEAR: Nm = 5 * MIL;

/// Everything on a sheet that a text has to keep off.
pub(super) struct Room(Vec<Thing>);

struct Thing {
    item: Item,
    solid: Solid,
    bounds: Rect,
    /// Nothing may ever lie on it.
    is_text: bool,
}

impl Room {
    /// `hits` is where everything is that is drawn, without the texts that are to find a place.
    pub(super) fn new(page: &Page, hits: impl IntoIterator<Item = (Item, Solid)>) -> Self {
        let mut room = Self(vec![]);
        for (item, solid) in hits {
            match item {
                Item::Pin(symbol, _) => {
                    let area = solid.bounds().grown(number_size(page, symbol));
                    room.add(item, Solid::upright(&area), false);
                }
                Item::Symbol(symbol) => {
                    room.add(item, solid, false);
                    drawn_texts(page, symbol).for_each(|area| room.take(item, area));
                }
                Item::Field(..) | Item::Label(_) | Item::Text(_) | Item::Sheet(_) | Item::SheetPin(..) => {
                    room.add(item, solid, true);
                }
                _ => room.add(item, solid, false),
            }
        }
        room
    }

    fn add(&mut self, item: Item, solid: Solid, is_text: bool) {
        self.0.push(Thing {
            item,
            bounds: solid.bounds(),
            solid,
            is_text,
        });
    }

    /// A text is there from now on.
    pub(super) fn take(&mut self, item: Item, area: Rect) {
        self.add(item, Solid::upright(&area), true);
    }

    /// The first of `places` where a text of a symbol is free of everything, or else that where it is on the least.
    /// `None` when it would lie on another text or a pin of its own at all of them.
    pub(super) fn first_free(&self, symbol: u32, text: &Rect, places: &[Point]) -> Option<Point> {
        let areas = places.iter().map(|by| moved(text, *by));
        let reach = areas.fold(Rect::EMPTY, Rect::union).grown(CLEAR);
        let near: Vec<&Thing> = self
            .others(text)
            .filter(|thing| thing.bounds.intersects(&reach))
            .collect();
        let mut best: Option<(usize, Point)> = None;
        for by in places {
            let area = moved(text, *by).grown(CLEAR);
            let on: Vec<_> = near.iter().filter(|thing| thing.solid.touches(&area)).collect();
            if on.iter().any(|thing| thing.bars(symbol)) {
                continue;
            }
            let much = on.iter().map(|thing| thing.weight()).sum();
            if much == 0 {
                return Some(*by);
            }
            if best.is_none_or(|best| much < best.0) {
                best = Some((much, *by));
            }
        }
        best.map(|best| best.1)
    }

    /// Something that a text of a symbol must not lie on in any case, and does here.
    pub(super) fn barring(&self, symbol: u32, text: &Rect, by: Point) -> Option<Rect> {
        let area = moved(text, by).grown(CLEAR);
        let mut others = self.others(text).filter(|thing| thing.bars(symbol));
        others
            .find(|thing| thing.solid.touches(&area))
            .map(|thing| thing.bounds)
    }

    /// What there is but for the ground a text stands on already, such as a frame round a part of the circuit.
    fn others(&self, text: &Rect) -> impl Iterator<Item = &Thing> {
        let Rect { min, max } = *text;
        self.0.iter().filter(move |thing| {
            let can_be_ground = matches!(thing.item, Item::Shape(_) | Item::Text(_) | Item::Symbol(_));
            !(can_be_ground && thing.bounds.contains(min) && thing.bounds.contains(max))
        })
    }
}

impl Thing {
    /// Whether no text of a symbol may ever lie on it.
    fn bars(&self, symbol: u32) -> bool {
        self.is_text || matches!(self.item, Item::Pin(own, _) if own == symbol)
    }

    /// How bad it is to lie on it. A line can be read through, and a symbol hardly.
    fn weight(&self) -> usize {
        if matches!(self.item, Item::Symbol(_)) { 3 } else { 1 }
    }
}

fn def<'a>(page: &Page<'a>, symbol: u32) -> Option<&'a SymbolDef> {
    let sheet = page.sheet();
    sheet.library.get(sheet.symbols[symbol as usize].def?).map(|def| &**def)
}

/// How large the numbers beside the pins of a symbol are, if they are shown.
fn number_size(page: &Page, symbol: u32) -> Nm {
    let def = def(page, symbol).filter(|def| def.show_pin_numbers);
    let pins = def.iter().flat_map(|def| &def.units).flat_map(|unit| &unit.pins);
    pins.map(|pin| pin.number_size).max().unwrap_or(0)
}

/// Where the texts are that belong to the drawing of a symbol. These are mostly a letter or two.
fn drawn_texts(page: &Page, symbol: u32) -> impl Iterator<Item = Rect> {
    let place = &page.sheet().symbols[symbol as usize];
    let units = def(page, symbol).into_iter().flat_map(|def| &def.units);
    let texts = units.flat_map(|unit| &unit.texts).filter(|text| text.visible);
    texts.map(|text| Rect::around([place.apply(text.at)]).grown(text.style.size.1))
}

/// Something that was moved.
pub(super) fn moved(r: &Rect, by: Point) -> Rect {
    Rect {
        min: r.min + by,
        max: r.max + by,
    }
}

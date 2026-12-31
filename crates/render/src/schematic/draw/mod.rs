//! What everything on a sheet looks like, as plain solids in named colours.
//!
//! - `wires`: wires, buses, junctions and crosses
//! - `symbols` and `pins`: symbols with all that is on them
//! - `labels` and `child`: labels and child sheets
//! - `shapes` and `words`: drawn shapes and texts
//! - `pair_flags`: what the rules ask of differential pairs, beside their wires
//! - `frame`: the frame of the page and its title block

mod child;
mod frame;
mod labels;
mod pair_flags;
mod pins;
mod readings;
mod shapes;
mod symbols;
mod wires;
mod words;

use ecad_model::*;
use ecad_nets::{Item, Owner, Page};

use super::painter::{LINE, PEN, Painter, Shade};
use crate::geometry::{self, Solid};
pub use frame::{frame, square};
pub use labels::{label, sheet_pin};
pub use pair_flags::pair_flags;
pub use pins::pin_ends;
pub use shapes::shape;
pub use symbols::symbol;
pub use wires::{dot, wire_colour, wire_width};

/// Everything on one use of a sheet but its frame.
pub fn sheet(p: &mut Painter, page: &Page) {
    let sheet = page.sheet();
    fn each<T>(list: &[T], kind: fn(u32) -> Item) -> impl Iterator<Item = Item> + use<T> {
        (0..list.len() as u32).map(kind)
    }
    each(&sheet.shapes, Item::Shape)
        .chain(each(&sheet.tables, Item::Table))
        .chain(each(&sheet.children, Item::Sheet))
        .chain(each(&sheet.wires, Item::Wire))
        .chain(each(&sheet.bus_entries, Item::BusEntry))
        .chain(each(&sheet.junctions, Item::Junction))
        .chain(each(&sheet.no_connects, Item::NoConnect))
        .chain(each(&sheet.symbols, Item::Symbol))
        .chain(each(&sheet.labels, Item::Label))
        .chain(each(&sheet.texts, Item::Text))
        .chain(each(&sheet.pictures, Item::Picture))
        .for_each(|item| one(p, page, item));
    labels::elsewhere(p, page);
    readings::readings(p, page);
}

/// One thing that is on the sheet, with all its parts.
pub fn one(p: &mut Painter, page: &Page, item: Item) {
    let sheet = page.sheet();
    p.owner = Some(item);
    match item {
        Item::Shape(i) => {
            let solids = shapes::shape(p, &sheet.shapes[i as usize], |p| p, Shade::Graphic as u32, 0);
            solids.into_iter().for_each(|s| p.hit(item, s));
        }
        Item::Sheet(i) => child::child(p, page, i as usize),
        Item::Wire(i) => wires::wire(p, page, i),
        Item::BusEntry(i) => wires::bus_entry(p, sheet.bus_entries[i as usize], i),
        Item::Junction(i) => wires::junction(p, page, &sheet.junctions[i as usize], i),
        Item::NoConnect(i) => wires::no_connect(p, sheet.no_connects[i as usize], i),
        Item::Symbol(i) => symbol(p, page, i as usize),
        Item::Label(i) => label(p, page, i as usize),
        Item::Text(i) if sheet.texts[i as usize].visible => text(p, page, &sheet.texts[i as usize], i),
        Item::Picture(i) => picture(p, &sheet.pictures[i as usize], i),
        Item::Table(i) => table(p, page, &sheet.tables[i as usize], i),
        // The others are parts of something.
        _ => {}
    }
    p.owner = None;
}

/// A picture from a file. A damaged one is a box with a cross, so that it can be found and deleted.
fn picture(p: &mut Painter, picture: &Picture, i: u32) {
    let area = picture.area();
    if ecad_picture::pixels(&picture.file).is_some() {
        p.picture(picture);
    } else {
        let [a, b, c, d] = geometry::corners(&area);
        p.strokes(LINE, Shade::Error as u32, PEN, &[a, b, c, d, a, c]);
        p.strokes(LINE, Shade::Error as u32, PEN, &[b, d]);
    }
    p.hit(Item::Picture(i), Solid::upright(&area));
}

/// A text of the sheet itself, in a box or without one.
fn text(p: &mut Painter, page: &Page, t: &SchText, i: u32) {
    let area = match t.boxed {
        Some(size) => Some(boxed(p, page, t, size)),
        None => {
            let words = page.shown(Owner::Sheet, &t.text);
            p.words(
                Shade::Quiet as u32,
                &words,
                t.at - Point::new(0, 250_000),
                t.angle,
                &t.style,
            )
        }
    };
    area.into_iter().for_each(|a| p.hit(Item::Text(i), a));
}

/// A text that breaks into the lines its box has room for.
fn boxed(p: &mut Painter, page: &Page, t: &SchText, (w, h): (Nm, Nm)) -> Solid {
    let words = page.shown(Owner::Sheet, &t.text);
    let area = Rect::around([t.at, t.at + Point::new(w, h)]);
    words::boxed(p, Shade::Quiet as u32, &words, t, area, t.style.size.1 * 3 / 4);
    Solid::upright(&area)
}

fn table(p: &mut Painter, page: &Page, table: &Table, i: u32) {
    for shape in table.shapes() {
        shapes::shape(p, &shape, |p| p, Shade::Graphic as u32, 0);
    }
    p.hit(Item::Table(i), Solid::upright(&table.area()));
    for n in 0..table.cells.len() {
        if let Some(text) = table.text(n) {
            boxed(p, page, &text, text.boxed.unwrap_or_default());
        }
        if !table.cells[n].is_covered() {
            p.hit(Item::Cell(i, n as u32), Solid::upright(&table.cell_area(n)));
        }
    }
}

/// Whether what an item is on is a bus. Until the nets are known again after an edit, that goes by what is there.
fn is_bus(page: &Page, item: Item) -> bool {
    let sheet = page.sheet();
    match (page.nets, item) {
        (Some(nets), _) => {
            let net = nets.net(page.instance, item);
            net.is_some_and(|n| !nets.members(n).is_empty())
        }
        (None, Item::Junction(i)) => {
            let at = sheet.junctions[i as usize].at;
            let mut buses = sheet.wires.iter().filter(|w| w.kind == WireKind::Bus);
            buses.any(|w| ecad_nets::touches(w.start, w.end, at, 0))
        }
        (None, Item::Label(i)) => ecad_nets::is_bus(&sheet.labels[i as usize].text),
        (None, Item::SheetPin(i, k)) => ecad_nets::is_bus(&sheet.children[i as usize].pins[k as usize].text),
        _ => false,
    }
}

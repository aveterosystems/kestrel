//! What everything on a sheet looks like, as plain solids in named colours.
//!
//! - `wires`: wires, buses, junctions and crosses
//! - `symbols` and `pins`: symbols with all that is on them
//! - `labels` and `child`: labels and child sheets
//! - `shapes` and `words`: drawn shapes and texts
//! - `paper` and `frame`: the page, its frame and title block

mod child;
mod frame;
mod labels;
mod paper;
mod pins;
mod shapes;
mod symbols;
mod wires;
mod words;

use ecad_model::*;
use ecad_nets::{Item, Owner, Page};

use super::painter::{Painter, Shade};
use crate::geometry::Solid;
pub use frame::frame;
pub use labels::{label, sheet_pin};
pub use paper::paper;
pub use pins::pin_ends;
pub use symbols::symbol;
pub use wires::{dot, wire_width};

/// Everything on one use of a sheet but its frame.
pub fn sheet(p: &mut Painter, page: &Page) {
    let sheet = page.sheet();
    for (s, i) in sheet.shapes.iter().zip(0..) {
        let solids = shapes::shape(p, s, |p| p, Shade::Graphic as u32, 0);
        solids.into_iter().for_each(|s| p.hit(Item::Shape(i), s));
    }
    (0..sheet.children.len()).for_each(|i| child::child(p, page, i));
    sheet.wires.iter().zip(0..).for_each(|(w, i)| wires::wire(p, w, i));
    let entries = sheet.bus_entries.iter().zip(0..);
    entries.for_each(|(&ends, i)| wires::bus_entry(p, ends, i));
    let junctions = sheet.junctions.iter().zip(0..);
    junctions.for_each(|(j, i)| wires::junction(p, page, j, i));
    let crosses = sheet.no_connects.iter().zip(0..);
    crosses.for_each(|(&at, i)| wires::no_connect(p, at, i));
    (0..sheet.symbols.len()).for_each(|i| symbol(p, page, i));
    (0..sheet.labels.len()).for_each(|i| label(p, page, i));
    for (t, i) in sheet.texts.iter().zip(0..).filter(|(t, _)| t.visible) {
        text(p, page, t, i);
    }
}

/// A text of the sheet itself, in a box or without one.
fn text(p: &mut Painter, page: &Page, t: &SchText, i: u32) {
    let words = page.shown(Owner::Sheet, &t.text);
    let colour = Shade::Quiet as u32;
    let area = match t.boxed {
        Some((w, h)) => {
            let area = Rect::around([t.at, t.at + Point::new(w, h)]);
            words::boxed(p, colour, &words, t, area, t.style.size.1 * 3 / 4);
            Some(Solid::upright(&area))
        }
        None => p.words(colour, &words, t.at - Point::new(0, 250_000), t.angle, &t.style),
    };
    area.into_iter().for_each(|a| p.hit(Item::Text(i), a));
}

/// Whether what an item is on is a bus.
fn is_bus(page: &Page, item: Item) -> bool {
    let bus = |n| page.nets.zip(n).is_some_and(|(nets, n)| !nets.members(n).is_empty());
    bus(page.nets.and_then(|n| n.net(page.instance, item)))
}

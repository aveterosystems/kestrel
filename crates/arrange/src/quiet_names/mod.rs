//! Names for the nets that one wire joins already, put on the sheet once everything else stands.
//!
//! Such a name tells the reader little, so nothing moves to make room for it. But a net has to be called something on
//! the board, in the checks and when somebody asks about it, and `Net-(U1-Pad3)` changes with the number of the part.
//!
//! - this file: which nets have no name yet, and what they were asked to be called
//! - `places`: where there is room for a name
//! - `alone`: whether a request asks for nothing but names
//! - `by_hand`: a name that somebody types for a net without one

mod alone;
mod by_hand;
mod places;

use std::sync::Arc;

use ecad_edit::schematic::Command;
use ecad_nets::{Group, Item, Nets, Page};

use crate::Error;
use crate::circuit::{PinKey, Reading, Who, has_name};
use crate::writing::Written;
pub(crate) use alone::is_only_names;
pub use by_hand::name_net;
use places::Taken;

/// Puts the names that were asked for on nets that have none on the sheet. One without any room stays without.
pub(crate) fn name_wires(written: &mut Written, sheet: u32, reading: &Reading) -> Result<(), Error> {
    let nets = Nets::build(&written.schematic);
    let page = Page {
        schematic: &written.schematic,
        instance: reading.instance,
        nets: None,
    };
    let is_here = |group: &&Group| group.instance as usize == page.instance && !group.bus;
    let mut taken = Taken::on(&page);
    let mut new = Vec::new();
    for group in nets.groups().iter().filter(is_here) {
        if has_name(page.schematic, &nets, group.net) {
            continue;
        }
        let Some(name) = asked_name(written, &page, reading, group) else {
            continue;
        };
        if let Some(place) = taken.place(&page, group, &name) {
            taken.take(&place);
            new.extend(place.into_new());
        }
    }
    if !new.is_empty() {
        written.run(Command::Add { sheet, new })?;
    }
    Ok(())
}

/// What the request calls the net that these pins are on.
fn asked_name(written: &Written, page: &Page, reading: &Reading, group: &Group) -> Option<Arc<str>> {
    group.items.iter().find_map(|item| {
        let Item::Pin(symbol, pin) = *item else { return None };
        let uuid = &page.sheet().symbols[symbol as usize].uuid;
        let old = || Who::Old(uuid.clone());
        let key = PinKey {
            instance: page.instance as u32,
            who: written.who.get(uuid).cloned().unwrap_or_else(old),
            pin,
        };
        let root = reading.joins.pin(&key)?;
        reading.joins.new_names(root).into_iter().next()
    })
}

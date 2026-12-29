//! Whether a request only gives names to nets that are there.

use std::collections::{HashMap, HashSet};

use ecad_model::Schematic;
use ecad_nets::{Item, Net, Nets, Page, pins};

use crate::Request;

/// Whether all that is asked for is a name for nets of the sheet, with the pins of each on one net already.
pub(crate) fn is_only_names(schematic: &Schematic, nets: &Nets, request: &Request) -> bool {
    let has_more = !(request.parts.is_empty()
        && request.unused.is_empty()
        && request.again.is_empty()
        && request.cut.is_empty()
        && request.notes.is_empty()
        && request.title.is_empty());
    if has_more || request.nets.is_empty() {
        return false;
    }
    let on = nets_of_pins(schematic, nets, request.sheet);
    request.nets.iter().all(|net| {
        let mut its: HashSet<Option<Net>> = HashSet::new();
        for pin in &net.pins {
            its.insert(on.get(&(&*pin.part, &*pin.number)).copied());
        }
        net.name.is_some() && !net.everywhere && its.len() == 1 && !its.contains(&None)
    })
}

/// The net of each pin of a sheet, by the reference of its part and its number.
fn nets_of_pins<'a>(schematic: &'a Schematic, nets: &Nets, sheet: u32) -> HashMap<(&'a str, &'a str), Net> {
    let mut on = HashMap::new();
    let uses = schematic.instances.iter().position(|of| of.sheet == sheet as usize);
    let Some(page) = uses.and_then(|instance| Page::new(schematic, instance)) else {
        return on;
    };
    for (n, symbol) in (0..).zip(page.sheet().symbols.iter()) {
        for (k, pin) in (0..).zip(pins(page.sheet(), symbol, page.unit(symbol))) {
            if let Some(net) = nets.net(page.instance, Item::Pin(n, k)) {
                on.insert((page.reference(symbol), &*pin.number), net);
            }
        }
    }
    on
}

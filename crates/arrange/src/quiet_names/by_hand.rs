//! A name that somebody types for a net without one.

use std::collections::HashSet;

use ecad_edit::schematic::{Command, Outcome};
use ecad_model::Schematic;
use ecad_nets::{Item, Nets, Page, escape, is_bus};

use super::places::Taken;
use crate::Error;
use crate::drawing::unfit;
use crate::writing::Written;

/// Gives a net a name with a label where there is room for one on its wires, or at the end of a short new wire. The net
/// is given by the name it goes by so far. Everything on the sheet stays where it is.
pub fn name_net(schematic: &Schematic, net: &str, name: &str) -> Result<Vec<Outcome>, Error> {
    if is_bus(&escape(name)) {
        return unfit("That's the name of a bus.");
    }
    let nets = Nets::build(schematic);
    let Some(net) = nets.named(net) else {
        return unfit("The schematic has no such net.");
    };
    let groups = nets.groups_of(net).iter().map(|&group| &nets.groups()[group as usize]);
    let found = groups.into_iter().find_map(|group| {
        let page = Page::new(schematic, group.instance as usize)?;
        let sheet = schematic.instances[group.instance as usize].sheet as u32;
        Some((sheet, Taken::on(&page).place(&page, group, name)?))
    });
    let Some((sheet, place)) = found else {
        return unfit("No room for a label. Move something away from the net first.");
    };
    let mut written = Written::on(schematic);
    let new = place.into_new().collect();
    written.run(Command::Add { sheet, new })?;
    // A label joins all nets of its name.
    let after = Nets::build(&written.schematic);
    let is_pin = |one: &&(u32, Item)| matches!(one.1, Item::Pin(..));
    let before: HashSet<_> = nets.items(net).iter().filter(is_pin).collect();
    let first = before.iter().next();
    let now = first.and_then(|(instance, item)| after.net(*instance as usize, *item));
    let now: HashSet<_> = now
        .map_or(&[][..], |now| after.items(now))
        .iter()
        .filter(is_pin)
        .collect();
    if now != before {
        return unfit(format!("Another net is called {name}. Choose a different name."));
    }
    Ok(written.outcomes)
}

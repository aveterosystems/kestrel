//! Wires and buses that do not belong together.
//!
//! Ported from KiCad: ercCheckBusToNetConflicts, ercCheckBusToBusConflicts and
//! ercCheckBusToBusEntryConflicts of eeschema/connection_graph.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use ecad_model::*;
use ecad_nets::{Group, Item, Owner, bus_group, escape, is_bus, unescape};

use super::checker::Checker;
use super::ends::bus_at;
use super::names::sentence;
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker) {
    for group in c.groups() {
        check_mixed(c, group);
        check_entry(c, group);
        check_shared(c, group);
    }
}

/// Whether something stands for a bus. `None` when it is neither a net nor a bus.
fn stands_for_bus(c: &Checker, group: &Group, item: Item) -> Option<bool> {
    let sheet = c.sheet(group.instance);
    let page = &c.pages[group.instance as usize];
    let text = match item {
        Item::Wire(i) => return Some(sheet.wires.get(i as usize)?.kind == WireKind::Bus),
        Item::Label(i) => {
            let label = sheet
                .labels
                .get(i as usize)
                .filter(|l| l.kind != LabelKind::Directive)?;
            page.shown(Owner::Label(i as usize), &label.text)
        }
        Item::SheetPin(i, n) => {
            let pin = sheet.children.get(i as usize)?.pins.get(n as usize)?;
            page.shown(Owner::Child(i as usize), &pin.text)
        }
        _ => return None,
    };
    // A name with a sum that was not worked out could be either.
    (!text.contains("@{")).then(|| is_bus(&escape(&text)))
}

/// A bus and a wire cannot be one.
fn check_mixed(c: &mut Checker, group: &Group) {
    let first = |bus| {
        let mut items = group.items.iter().copied();
        items.find(|&i| stands_for_bus(c, group, i) == Some(bus))
    };
    let (Some(net), Some(bus)) = (first(false), first(true)) else {
        return;
    };
    let spots: Vec<Spot> = vec![(group.instance, net), (group.instance, bus)];
    let text = format!(
        "{} is joined to {}, which is a bus.",
        sentence(&c.name(spots[0])),
        c.name(spots[1])
    );
    c.report(Kind::BusToNetConflict, spots, text);
}

/// A wire that comes off a bus has to have the name of one of its nets.
fn check_entry(c: &mut Checker, group: &Group) {
    let Some(driver) = group.driver else { return };
    let sheet = c.sheet(group.instance);
    let entry = group.items.iter().find_map(|&i| match i {
        Item::BusEntry(e) => Some((i, *sheet.bus_entries.get(e as usize)?)),
        _ => None,
    });
    let Some((entry, (start, end))) = entry else { return };
    let Some(bus) = bus_at(sheet, start).or_else(|| bus_at(sheet, end)) else {
        return;
    };
    let bus = Item::Wire(bus as u32);
    let carrier = c
        .nets
        .groups()
        .iter()
        .find(|g| g.instance == group.instance && g.items.contains(&bus));
    // A bus without a name has no nets to miss.
    let Some(carrier) = carrier.filter(|g| g.driver.is_some()) else {
        return;
    };
    // Names that hold everywhere go before those of a bus.
    let everywhere = match driver {
        Item::Label(i) => matches!(sheet.labels[i as usize].kind, LabelKind::Global(_)),
        _ => c.pin((group.instance, driver)).is_some_and(|p| p.is_global_power()),
    };
    if everywhere || carrier.members.contains(&group.local) {
        return;
    }
    let spots = vec![(group.instance, entry), (group.instance, bus)];
    let [name, bus] = [&group.local, &carrier.local].map(|n| unescape(n));
    let text = format!("Net {name} is on bus {bus}, which does not carry it.");
    c.report(Kind::NetNotBusMember, spots, text);
}

/// Buses that are joined have to share a net at least.
fn check_shared(c: &mut Checker, group: &Group) {
    if !group.bus {
        return;
    }
    let sheet = c.sheet(group.instance);
    // Numbered buses join by place, whatever they are called.
    let first = |port: bool| {
        group.items.iter().find_map(|&item| {
            let (text, owner, is_port) = match item {
                Item::Label(i) => {
                    let label = sheet.labels.get(i as usize)?;
                    let is_port = match label.kind {
                        LabelKind::Global(_) => false,
                        LabelKind::Hierarchical(_) => true,
                        _ => return None,
                    };
                    (&label.text, Owner::Label(i as usize), is_port)
                }
                Item::SheetPin(i, n) => {
                    let pin = sheet.children.get(i as usize)?.pins.get(n as usize)?;
                    (&pin.text, Owner::Child(i as usize), true)
                }
                _ => return None,
            };
            let text = c.pages[group.instance as usize].shown(owner, text);
            let nets = bus_group(c.schematic, &text).filter(|_| is_port == port)?;
            Some(((group.instance, item), nets))
        })
    };
    let (Some((global, ours)), Some((port, theirs))) = (first(false), first(true)) else {
        return;
    };
    if !ours.iter().any(|n| theirs.contains(n)) {
        let text = format!(
            "{} and {} are joined but share no nets.",
            sentence(&c.name(global)),
            c.name(port)
        );
        c.report(Kind::BusToBusConflict, vec![global, port], text);
    }
}

//! Loose wires, points off the grid and crowded junctions.
//!
//! Ported from KiCad: ercCheckFloatingWires and ercCheckDanglingWireEndpoints of
//! eeschema/connection_graph.cpp, and ERC_TESTER::TestOffGridEndpoints and TestFourWayJunction of
//! eeschema/erc/erc.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use ecad_model::*;
use ecad_nets::{Group, Item};

use super::checker::Checker;
use super::names::{listed, sentence};
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker) {
    for group in c.groups() {
        check_loose(c, group);
        check_ends(c, group);
    }
    for instance in c.first_uses() {
        check_grid(c, instance);
    }
    if c.wants(Kind::FourWayJunction) {
        (0..c.pages.len()).for_each(|instance| check_crowds(c, instance));
    }
}

/// The wires and bus entries of a group. Buses are not among them.
fn wires(c: &Checker, group: &Group) -> Vec<Spot> {
    let sheet = c.sheet(group.instance);
    let wire = |i: &Item| match i {
        Item::Wire(w) => sheet.wires.get(*w as usize).is_some_and(|w| w.kind == WireKind::Wire),
        _ => matches!(i, Item::BusEntry(_)),
    };
    let items = group.items.iter().copied().filter(wire);
    items.map(|i| (group.instance, i)).collect()
}

fn check_loose(c: &mut Checker, group: &Group) {
    if group.driver.is_some() {
        return;
    }
    let mut wires = wires(c, group);
    wires.truncate(4);
    c.report(
        Kind::WireDangling,
        wires,
        "A wire does not join any pin or label.".to_owned(),
    );
}

fn check_ends(c: &mut Checker, group: &Group) {
    let sheet = c.sheet(group.instance);
    let ends = &c.ends[group.instance as usize];
    let mut loose = vec![];
    for spot in wires(c, group) {
        let (points, dangles, text) = match spot.1 {
            Item::Wire(i) => {
                let wire = &sheet.wires[i as usize];
                (
                    [wire.start, wire.end],
                    ends.wires[i as usize],
                    "The end of a wire joins nothing.",
                )
            }
            Item::BusEntry(i) => {
                let (start, end) = sheet.bus_entries[i as usize];
                (
                    [start, end],
                    ends.entries[i as usize],
                    "The end of a bus entry joins nothing.",
                )
            }
            _ => continue,
        };
        let points = points.into_iter().zip(dangles).filter(|p| p.1);
        loose.extend(points.map(|(at, _)| (spot, at, text)));
    }
    for (spot, at, text) in loose {
        c.report_at(Kind::UnconnectedWireEndpoint, vec![spot], at, text.to_owned());
    }
}

fn check_grid(c: &mut Checker, instance: usize) {
    // KiCad keeps places on a sheet in steps of 100 nm.
    let grid = (c.settings.grid / 100).max(1);
    let off = |p: &Point| (p.x / 100) % grid != 0 || (p.y / 100) % grid != 0;
    let sheet = c.sheet(instance as u32);
    let mut found: Vec<(Item, Point)> = vec![];
    for (i, w) in sheet.wires.iter().enumerate() {
        let end = [w.start, w.end].into_iter().find(off);
        found.extend(end.map(|p| (Item::Wire(i as u32), p)));
    }
    for (i, &(start, end)) in sheet.bus_entries.iter().enumerate() {
        let ends = [start, end].into_iter().filter(off);
        found.extend(ends.map(|p| (Item::BusEntry(i as u32), p)));
    }
    for pins in &c.pins[instance] {
        // The first says enough, as the others are off with it.
        let pin = pins.iter().find(|p| p.pin.kind != PinKind::NoConnect && off(&p.at));
        found.extend(pin.map(|p| (p.spot().1, p.at)));
    }
    for (item, at) in found {
        let spot = (instance as u32, item);
        let text = format!("{} is off the grid.", sentence(&c.name(spot)));
        c.report_at(Kind::EndpointOffGrid, vec![spot], at, text);
    }
}

/// Finds points where four or more wires and pins meet, which are easy to misread.
fn check_crowds(c: &mut Checker, instance: usize) {
    let mut found = vec![];
    for (at, items) in c.ends[instance].all() {
        let mut here: Vec<Spot> = vec![];
        for &item in items {
            // Pins of one part at one point count as one.
            let counts = match item {
                Item::Wire(_) => true,
                Item::Pin(s, _) => !here.iter().any(|o| matches!(o.1, Item::Pin(t, _) if s == t)),
                _ => false,
            };
            if counts {
                here.push((instance as u32, item));
            }
        }
        if here.len() >= 4 {
            here.sort_by_key(|s| !matches!(s.1, Item::Pin(..)));
            here.truncate(4);
            found.push((at, here));
        }
    }
    found.sort_by_key(|f| f.0);
    for (at, spots) in found {
        let names: Vec<String> = spots.iter().map(|&s| c.name(s)).collect();
        let text = format!("{} all meet at one point.", sentence(&listed(&names)));
        c.report_at(Kind::FourWayJunction, spots, at, text);
    }
}

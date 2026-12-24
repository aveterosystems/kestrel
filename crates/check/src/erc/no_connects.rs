//! Pins that join nothing, and no-connect marks that are wrong about it.
//!
//! Ported from KiCad: ercCheckNoConnects of eeschema/connection_graph.cpp and
//! ERC_TESTER::TestNoConnectPins of eeschema/erc/erc.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::collections::BTreeMap;

use ecad_model::*;
use ecad_nets::{Group, Item};

use super::checker::{Checker, Pin};
use super::names::{listed, sentence};
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker) {
    for group in c.groups() {
        match c.no_connect(group) {
            Some(mark) => check_mark(c, group, mark),
            None => check_pins(c, group),
        }
    }
    for instance in 0..c.pages.len() {
        check_kinds(c, instance);
    }
}

impl Checker<'_> {
    /// What says that a group joins nothing: a mark, or a pin that is made so.
    pub fn no_connect(&self, group: &Group) -> Option<Spot> {
        let spots = || group.items.iter().map(|&i| (group.instance, i));
        let pin = |s: &Spot| self.pin(*s).is_some_and(|p| p.pin.kind == PinKind::NoConnect);
        spots()
            .find(|s| matches!(s.1, Item::NoConnect(_)))
            .or_else(|| spots().find(pin))
    }
}

fn is_label(i: &Item, sheet: &Sheet, wanted: fn(LabelKind) -> bool) -> bool {
    matches!(i, Item::Label(l) if sheet.labels.get(*l as usize).is_some_and(|l| wanted(l.kind)))
}

fn check_mark(c: &mut Checker, group: &Group, mark: Spot) {
    let sheet = c.sheet(group.instance);
    let at = c.at(mark);
    let hierarchical =
        |i: &Item| matches!(i, Item::SheetPin(..)) || is_label(i, sheet, |k| matches!(k, LabelKind::Hierarchical(_)));
    let mut links = group.items.iter().filter(|i| hierarchical(i)).peekable();
    let own = |i: &Item| matches!(i, Item::Pin(..) | Item::Label(_)) && !hierarchical(i);
    // A mark on the way to another sheet says that the way is not used, whatever is over there.
    if links.peek().is_some() && !group.items.iter().any(own) || links.any(|&i| c.at((group.instance, i)) == at) {
        return;
    }
    let made_so = |p: &Pin| p.at == at && p.pin.kind == PinKind::NoConnect;
    if c.pins[group.instance as usize].iter().flatten().any(made_so) {
        return;
    }
    let mut pins: Vec<Pin> = vec![];
    let mut labelled = false;
    for g in c.groups_like(group) {
        for pin in c.pins_on(g) {
            if !pins.iter().any(|p| p.is_stacked(&pin)) {
                pins.push(pin);
            }
        }
        let sheet = c.sheet(g.instance);
        labelled |= g
            .items
            .iter()
            .any(|i| is_label(i, sheet, |k| k != LabelKind::Directive));
    }
    if pins.len() > 1 {
        let here = c.pins_on(group).first().map(Pin::spot);
        let what = here.unwrap_or(mark);
        let text = format!(
            "{} has a no-connect mark, but joins other pins.",
            sentence(&c.name(what))
        );
        c.report(Kind::NoConnectConnected, here.into_iter().chain([mark]).collect(), text);
    } else if pins.is_empty() && !labelled {
        let text = "A no-connect mark is on nothing.".to_owned();
        c.report(Kind::NoConnectDangling, vec![mark], text);
    }
}

fn check_pins(c: &mut Checker, group: &Group) {
    let pins = c.pins_on(group);
    let Some(first) = pins.first() else { return };
    let sheet = c.sheet(group.instance);
    let names = |i: &Item| matches!(i, Item::SheetPin(..)) || is_label(i, sheet, |k| k != LabelKind::Directive);
    // Power symbols alone join nothing, however many there are.
    let apart = pins.iter().any(|p| !p.definition.power) && pins.iter().any(|p| !p.is_stacked(first));
    let joined = group.items.iter().any(names) || apart;
    // A power input of a part says more than whatever else is there.
    let mut inputs = pins.iter().filter(|p| p.pin.kind == PinKind::PowerIn && !p.is_power());
    let pin = inputs.next().unwrap_or(first);
    let may_be_loose = matches!(pin.pin.kind, PinKind::NoConnect | PinKind::Free);
    // shortcut: a pin whose own net name is that of a label elsewhere is reported, although the two
    // share a net. Let it off if someone ever writes a label such as `Net-(R1-Pad1)`.
    let mut loose = vec![];
    if !joined && !may_be_loose {
        loose.push(pin.spot());
    }
    if pins.len() > 1 {
        // Power symbols join by name, but one that touches nothing is a slip all the same.
        let ends = &c.ends[group.instance as usize];
        let alone = pins.iter().filter(|p| p.definition.power && ends.at(p.at).len() == 1);
        loose.extend(alone.map(Pin::spot));
    }
    for spot in loose {
        let text = format!("{} is not connected.", sentence(&c.name(spot)));
        c.report(Kind::PinNotConnected, vec![spot], text);
    }
}

/// Finds pins that must join nothing and touch something all the same.
fn check_kinds(c: &mut Checker, instance: usize) {
    let mut here: BTreeMap<Point, Vec<Spot>> = BTreeMap::new();
    let never = |p: &&Pin| p.pin.kind == PinKind::NoConnect;
    for pin in c.pins[instance].iter().flatten().filter(never) {
        here.entry(pin.at).or_default().push(pin.spot());
    }
    for (at, mut spots) in here {
        let others = c.ends[instance].at(at).iter().map(|&i| (instance as u32, i));
        let others: Vec<Spot> = others
            .filter(|s| !spots.contains(s) && !matches!(s.1, Item::NoConnect(_)))
            .collect();
        if others.is_empty() {
            continue;
        }
        let names: Vec<String> = others.iter().take(3).map(|&s| c.name(s)).collect();
        let text = format!(
            "{} must not be connected, but touches {}.",
            sentence(&c.name(spots[0])),
            listed(&names)
        );
        spots.extend(others);
        spots.truncate(4);
        c.report_at(Kind::NoConnectConnected, spots, at, text);
    }
}

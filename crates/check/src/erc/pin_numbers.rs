//! Pins that share a number, or have an odd one, and ground pins.
//!
//! Ported from KiCad: ERC_TESTER::TestDuplicatePinNets, TestMultUnitPinConflicts, TestGroundPins and
//! TestStackedPinNotation of eeschema/erc/erc.cpp.
//! Copyright (C) 2011 Wayne Stambaugh <stambaughw@gmail.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{BTreeMap, HashMap};

use ecad_model::*;
use ecad_nets::{Net, stacked};

use super::checker::{Checker, Pin};
use super::names::sentence;
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker) {
    for instance in 0..c.pages.len() {
        for symbol in 0..c.pins[instance].len() {
            let pins = c.pins[instance][symbol].clone();
            check_numbers(c, &pins);
            check_ground(c, &pins);
            for pin in &pins {
                check_stacked(c, pin);
            }
        }
    }
    check_units(c);
}

fn net(c: &Checker, pin: &Pin) -> Option<Net> {
    c.nets.net(pin.instance as usize, pin.spot().1)
}

fn report_two_nets(c: &mut Checker, kind: Kind, a: Spot, b: Spot) {
    let text = format!(
        "{} is on two nets: {} and {}.",
        sentence(&c.name(a)),
        c.net_name(a),
        c.net_name(b)
    );
    c.report(kind, vec![a, b], text);
}

/// Pins of one part with one number are one pad, which can only be on one net.
fn check_numbers(c: &mut Checker, pins: &[Pin]) {
    if pins.first().is_none_or(|p| p.definition.same_numbers_join) {
        return;
    }
    let mut first: BTreeMap<&str, (&Pin, bool)> = BTreeMap::new();
    for pin in pins {
        let (one, reported) = *first.entry(&pin.pin.number).or_insert((pin, false));
        if !reported && net(c, one) != net(c, pin) {
            first.insert(&pin.pin.number, (one, true));
            report_two_nets(c, Kind::DuplicatePins, one.spot(), pin.spot());
        }
    }
}

/// The same for pins that several units of a part have.
fn check_units(c: &mut Checker) {
    let mut first: HashMap<(&str, &str), Pin> = HashMap::new();
    let mut found = vec![];
    for (page, symbols) in c.pages.iter().zip(&c.pins) {
        for pin in symbols.iter().flatten() {
            let several = pin.definition.units.iter().any(|u| u.unit > 1);
            // Without a net name there is nothing to compare.
            let named = |p: &Pin| net(c, p).filter(|&n| !c.nets.name(n).is_empty());
            let Some(own) = named(pin).filter(|_| several) else {
                continue;
            };
            let key = (page.reference(pin.owner), &*pin.pin.number);
            let one = first.entry(key).or_insert(*pin);
            if net(c, one) != Some(own) {
                found.push((pin.spot(), one.spot()));
            }
        }
    }
    for (pin, one) in found {
        report_two_nets(c, Kind::DifferentUnitNet, pin, one);
    }
}

fn is_ground(name: &str) -> bool {
    let name = name.to_uppercase();
    name.contains("GND") || name.starts_with("EARTH_") || ["EARTH", "VSS", "VSSA"].contains(&&*name)
}

/// Finds ground pins that are not on ground, on parts that have another ground pin that is.
fn check_ground(c: &mut Checker, pins: &[Pin]) {
    let power = |p: &&Pin| matches!(p.pin.kind, PinKind::PowerIn | PinKind::PowerOut);
    let on_ground = |p: &Pin| {
        let name = net(c, p).map_or("", |n| c.nets.name(n));
        is_ground(name.rsplit('/').next().unwrap_or(name))
    };
    let (good, others): (Vec<&Pin>, Vec<&Pin>) = pins.iter().filter(power).partition(|p| on_ground(p));
    if good.is_empty() {
        return;
    }
    for pin in others.into_iter().filter(|p| is_ground(&p.pin.name)) {
        let text = format!(
            "{} is a ground pin, but is not on ground.",
            sentence(&c.name(pin.spot()))
        );
        c.report(Kind::GroundPinNotGround, vec![pin.spot()], text);
    }
}

/// `[1-3,5]` stands for several pads. Something close to it is a slip.
fn check_stacked(c: &mut Checker, pin: &Pin) {
    let number = &pin.pin.number;
    if number.contains(['[', ']']) && stacked(number).is_none() {
        let text = format!(
            "{} has a number that is not a proper list of pads.",
            sentence(&c.name(pin.spot()))
        );
        c.report(Kind::StackedPinName, vec![pin.spot()], text);
    }
}

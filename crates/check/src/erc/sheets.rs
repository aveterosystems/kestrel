//! Child sheets with one name, and pins that match no label.
//!
//! Ported from KiCad: ercCheckHierSheets of eeschema/connection_graph.cpp and
//! ERC_TESTER::TestDuplicateSheetNames of eeschema/erc/erc.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::collections::BTreeMap;

use ecad_model::LabelKind;
use ecad_nets::{Item, Owner};

use super::checker::Checker;
use super::names::sentence;
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker) {
    for instance in c.first_uses() {
        check_names(c, instance as u32);
    }
    check_top(c);
    for instance in 0..c.pages.len() as u32 {
        for child in 0..c.sheet(instance).children.len() {
            check_pins(c, instance, child);
        }
    }
}

fn check_names(c: &mut Checker, instance: u32) {
    let children = &c.sheet(instance).children;
    for (n, a) in children.iter().enumerate() {
        for (m, b) in children.iter().enumerate().skip(n + 1) {
            if a.name.to_lowercase() == b.name.to_lowercase() {
                let spots = [n, m].map(|i| (instance, Item::Sheet(i as u32)));
                let text = format!("Two sheets are named {}.", a.name);
                c.report(Kind::DuplicateSheetNames, spots.to_vec(), text);
            }
        }
    }
}

/// Hierarchical labels on a sheet, with the last of each name.
fn labels(c: &Checker, instance: u32) -> BTreeMap<String, Spot> {
    let page = &c.pages[instance as usize];
    let labels = page.sheet().labels.iter().enumerate();
    let labels = labels.filter(|(_, l)| matches!(l.kind, LabelKind::Hierarchical(_)));
    let named = labels.map(|(i, l)| {
        let text = page.shown(Owner::Label(i), &l.text).into_owned();
        (text, (instance, Item::Label(i as u32)))
    });
    named.collect()
}

/// Nothing is above the top sheet for its hierarchical labels to join.
fn check_top(c: &mut Checker) {
    if c.pages.is_empty() {
        return;
    }
    for i in 0..c.sheet(0).labels.len() {
        let spot = (0, Item::Label(i as u32));
        if matches!(c.sheet(0).labels[i].kind, LabelKind::Hierarchical(_)) {
            let text = format!(
                "{} is on the top-level sheet, so it has no parent to connect to.",
                sentence(&c.name(spot))
            );
            c.report(Kind::PinNotConnected, vec![spot], text);
        }
    }
}

fn check_pins(c: &mut Checker, instance: u32, child: usize) {
    let sheet = &c.sheet(instance).children[child];
    let page = &c.pages[instance as usize];
    let mut pins: BTreeMap<String, Spot> = BTreeMap::new();
    let mut loose = vec![];
    for (n, pin) in sheet.pins.iter().enumerate() {
        let item = Item::SheetPin(child as u32, n as u32);
        let text = page.shown(Owner::Child(child), &pin.text).into_owned();
        pins.insert(text, (instance, item));
        if c.ends[instance as usize].dangles(item) {
            loose.push((instance, item));
        }
    }
    for spot in loose {
        let text = format!("{} isn't connected.", sentence(&c.name(spot)));
        c.report(Kind::PinNotConnected, vec![spot], text);
    }
    let path = format!("{}/{}", c.schematic.instances[instance as usize].path, sheet.uuid);
    // A sheet whose file is missing is reported when it is loaded.
    let Some(below) = c.schematic.instances.iter().position(|i| *i.path == *path) else {
        return;
    };
    let labels = labels(c, below as u32);
    for (name, &pin) in pins.iter().filter(|p| !labels.contains_key(p.0)) {
        let text = format!(
            "Sheet {} has pin {name} but no matching hierarchical label.",
            sheet.name
        );
        c.report(Kind::HierLabelMismatch, vec![pin], text);
    }
    for (name, &label) in labels.iter().filter(|l| !pins.contains_key(l.0)) {
        let text = format!("Hierarchical label {name} has no matching pin on sheet {}.", sheet.name);
        c.report(Kind::HierLabelMismatch, vec![label], text);
    }
}

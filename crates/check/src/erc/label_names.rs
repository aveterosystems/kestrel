//! Names that are too alike, and nets with several.
//!
//! Ported from KiCad: ercCheckMultipleDrivers of eeschema/connection_graph.cpp, and
//! ERC_TESTER::TestSimilarLabels and TestSameLocalGlobalLabel of eeschema/erc/erc.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::collections::BTreeMap;

use ecad_model::LabelKind;
use ecad_nets::{Group, Item, unescape};

use super::checker::Checker;
use super::names::sentence;
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker) {
    for group in c.groups() {
        check_several(c, group);
    }
    let names = names(c);
    check_alike(c, &names);
    check_local_and_global(c, &names);
}

/// A label or power symbol, and the name it gives.
struct Name {
    spot: Spot,
    text: String,
    reach: NameReach,
}

#[derive(Clone, Copy, PartialEq)]
enum NameReach {
    Sheet,
    Everywhere,
    /// Up to the sheet above.
    Hierarchy,
}

impl Name {
    fn is_power(&self) -> bool {
        matches!(self.spot.1, Item::Pin(..))
    }

    fn is_local_label(&self) -> bool {
        self.reach == NameReach::Sheet && !self.is_power()
    }
}

fn names(c: &Checker) -> Vec<Name> {
    let mut all = vec![];
    for group in c.nets.groups() {
        for (item, name) in &group.names {
            let spot = (group.instance, *item);
            let reach = match (item, c.pin(spot)) {
                (_, Some(pin)) if pin.is_global_power() => NameReach::Everywhere,
                (_, Some(pin)) if pin.is_power() => NameReach::Sheet,
                (Item::Label(i), _) => match c.sheet(group.instance).labels[*i as usize].kind {
                    LabelKind::Local => NameReach::Sheet,
                    LabelKind::Global(_) => NameReach::Everywhere,
                    LabelKind::Hierarchical(_) => NameReach::Hierarchy,
                    LabelKind::Directive => continue,
                },
                _ => continue,
            };
            let text = unescape(name);
            all.push(Name { spot, text, reach });
        }
    }
    all.sort_by_key(|n| n.spot);
    all
}

/// Reports a net with more than one name, once.
fn check_several(c: &mut Checker, group: &Group) {
    let Some(driver) = group.driver else { return };
    let Some((_, chosen)) = group.names.iter().find(|n| n.0 == driver) else {
        return;
    };
    let names_it = |item: Item| match item {
        Item::Label(_) => true,
        Item::Pin(..) => c.pin((group.instance, item)).is_some_and(|p| p.is_power()),
        _ => false,
    };
    let other = group
        .names
        .iter()
        .find(|(item, name)| names_it(*item) && name != chosen);
    if let Some((item, name)) = other {
        let [chosen, name] = [chosen, name].map(|n| unescape(n));
        let text = format!("One net is called both {chosen} and {name}. It gets the name {chosen}.");
        let spots = vec![(group.instance, driver), (group.instance, *item)];
        let at = c.at(spots[1]);
        c.report_at(Kind::MultipleNetNames, spots, at, text);
    }
}

/// Reports every two names that differ only in capitals.
fn check_alike(c: &mut Checker, names: &[Name]) {
    let mut alike: BTreeMap<String, Vec<&Name>> = BTreeMap::new();
    for name in names {
        // A hidden pin of an old part is not something anyone wrote.
        if !c.pin(name.spot).is_some_and(|p| !p.definition.power) {
            alike.entry(name.text.to_lowercase()).or_default().push(name);
        }
    }
    for group in alike.into_values() {
        for (n, a) in group.iter().enumerate() {
            for b in &group[n + 1..] {
                let apart = a.is_local_label() && b.is_local_label() && a.spot.0 != b.spot.0;
                if a.text == b.text || apart {
                    continue;
                }
                let kind = match (a.is_power(), b.is_power()) {
                    (true, true) => Kind::SimilarPower,
                    (false, false) => Kind::SimilarLabels,
                    _ => Kind::SimilarLabelAndPower,
                };
                let (first, second) = (c.name(a.spot), c.name(b.spot));
                let text = format!("{} and {second} differ only in capitals.", sentence(&first));
                c.report(kind, vec![a.spot, b.spot], text);
            }
        }
    }
}

/// Reports names that count on one sheet and are used everywhere too, once each.
fn check_local_and_global(c: &mut Checker, names: &[Name]) {
    let mut first: BTreeMap<&str, [Option<&Name>; 2]> = BTreeMap::new();
    for name in names.iter().filter(|n| n.reach != NameReach::Hierarchy) {
        let everywhere = name.reach == NameReach::Everywhere;
        first.entry(&name.text).or_default()[usize::from(everywhere)].get_or_insert(name);
    }
    for (text, found) in first {
        let [Some(local), Some(global)] = found else { continue };
        let kind = if local.is_power() && global.is_power() {
            Kind::SameLocalGlobalPower
        } else {
            Kind::SameLocalGlobalLabel
        };
        let text = format!("{text} names a net on one sheet and another net everywhere.");
        c.report(kind, vec![global.spot, local.spot], text);
    }
}

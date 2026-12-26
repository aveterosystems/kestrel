//! Labels that reach nothing, or little.
//!
//! Ported from KiCad: ercCheckLabels, ercCheckDirectiveLabels and ercCheckSingleGlobalLabel of
//! eeschema/connection_graph.cpp, and ERC_TESTER::TestLabelMultipleWires of eeschema/erc/erc.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::collections::{BTreeMap, HashSet};

use ecad_model::*;
use ecad_nets::{Group, Item, Owner, touches};

use super::checker::Checker;
use super::names::sentence;
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker) {
    for group in c.groups() {
        check_group(c, group);
    }
    for instance in 0..c.pages.len() {
        check_directives(c, instance);
        check_several_wires(c, instance);
    }
    check_single_globals(c);
}

/// How far a net class label may be off the edge of a rule area.
const NEAR: Nm = 500;

fn report_dangling(c: &mut Checker, spot: Spot) {
    let text = format!("{} isn't connected to anything.", sentence(&c.name(spot)));
    c.report(Kind::LabelDangling, vec![spot], text);
}

fn kind(c: &Checker, (instance, item): Spot) -> Option<LabelKind> {
    let Item::Label(i) = item else { return None };
    c.sheet(instance).labels.get(i as usize).map(|l| l.kind)
}

fn is_hierarchical(kind: Option<LabelKind>) -> bool {
    matches!(kind, Some(LabelKind::Hierarchical(_)))
}

/// The ways a group leads to other sheets: its sheet pins, and the names of its hierarchical labels.
fn ways_out(c: &Checker, group: &Group) -> usize {
    let pins = group.items.iter().filter(|i| matches!(i, Item::SheetPin(..))).count();
    let labels = group
        .names
        .iter()
        .filter(|n| is_hierarchical(kind(c, (group.instance, n.0))));
    pins + labels.map(|n| &n.1).collect::<HashSet<_>>().len()
}

fn pins_in(group: &Group) -> usize {
    group.items.iter().filter(|i| matches!(i, Item::Pin(..))).count()
}

fn check_group(c: &mut Checker, group: &Group) {
    // Many a bus is there only once, which is fine as long as its nets are.
    if group.driver.is_none() || group.bus {
        return;
    }
    let spots = group.items.iter().map(|&i| (group.instance, i));
    let labels: Vec<Spot> = spots
        .filter(|&s| kind(c, s).is_some_and(|k| k != LabelKind::Directive))
        .collect();
    let ends = &c.ends[group.instance as usize];
    if let Some(&loose) = labels.iter().find(|l| ends.dangles(l.1)) {
        return report_dangling(c, loose);
    }
    let own = pins_in(group);
    if labels.is_empty() || own > 1 {
        return;
    }
    let reach = Reach::of(c, group);
    for label in labels {
        let local = kind(c, label) == Some(LabelKind::Local);
        if reach.pins == 1 && !reach.marked {
            let text = format!("{} is connected to only one pin.", sentence(&c.name(label)));
            c.report(Kind::IsolatedPinLabel, vec![label], text);
        }
        let elsewhere = local && reach.pins_here == 0 && reach.pins > 1 && !reach.marked && !reach.leads_on;
        if reach.pins == 0 || elsewhere {
            report_dangling(c, label);
        }
    }
}

/// What a group is joined to by name.
struct Reach {
    pins: usize,
    /// Those on the same use of the sheet.
    pins_here: usize,
    /// Whether something says that it joins nothing on purpose.
    marked: bool,
    /// Whether it carries a signal to other sheets, for which it needs no pins of its own.
    leads_on: bool,
}

impl Reach {
    fn of(c: &Checker, group: &Group) -> Self {
        let buses: Vec<&Group> = group.buses.iter().map(|&b| &c.nets.groups()[b as usize]).collect();
        let out = ways_out(c, group);
        let mut reach = Self {
            pins: 0,
            pins_here: 0,
            marked: buses.iter().any(|b| bus_is_marked(c, b)),
            leads_on: out > 1 || (out > 0 && buses.iter().any(|b| ways_out(c, b) > 0)),
        };
        for g in c.groups_like(group) {
            let pins = pins_in(g);
            reach.pins += pins;
            reach.marked |= c.no_connect(g).is_some();
            if g.instance == group.instance {
                reach.pins_here += pins;
                reach.leads_on |= !std::ptr::eq(g, group) && ways_out(c, g) > 0;
            }
        }
        reach
    }
}

/// Whether a bus, or the bus it comes from on a sheet above, has a no-connect mark.
fn bus_is_marked(c: &Checker, bus: &Group) -> bool {
    let mut at = Some(bus);
    while let Some(group) = at {
        if c.no_connect(group).is_some() {
            return true;
        }
        // Every step goes a sheet up, so this ends.
        at = above(c, group);
    }
    false
}

/// The group on the sheet above that a hierarchical label of this one leads to.
fn above<'a>(c: &Checker<'a>, group: &Group) -> Option<&'a Group> {
    let here = &c.schematic.instances[group.instance as usize];
    let parent = here.parent? as u32;
    let own = here.path.rsplit('/').next()?;
    let child = c.sheet(parent).children.iter().position(|s| *s.uuid == *own)?;
    let labels = group
        .names
        .iter()
        .filter(|n| is_hierarchical(kind(c, (group.instance, n.0))));
    let labels: HashSet<&String> = labels.map(|n| &n.1).collect();
    let leads = |g: &&Group| {
        let pin = |n: &(Item, String)| matches!(n.0, Item::SheetPin(i, _) if i as usize == child);
        g.instance == parent && g.names.iter().any(|n| pin(n) && labels.contains(&n.1))
    };
    let all = c.nets.groups();
    c.nets
        .groups_of(group.net)
        .iter()
        .map(|&g| &all[g as usize])
        .find(leads)
}

/// Net class labels belong on a wire or on the edge of a rule area.
fn check_directives(c: &mut Checker, instance: usize) {
    let sheet = c.sheet(instance as u32);
    let on_edge = |p: Point| {
        let areas = sheet.rule_areas.iter().filter_map(|&a| sheet.shapes.get(a as usize));
        areas.into_iter().any(|a| match &a.kind {
            ShapeKind::Polygon(outlines) => outlines.iter().any(|o| near_edge(o, p)),
            _ => false,
        })
    };
    for (i, label) in sheet.labels.iter().enumerate() {
        let item = Item::Label(i as u32);
        if label.kind == LabelKind::Directive && c.ends[instance].dangles(item) && !on_edge(label.at) {
            report_dangling(c, (instance as u32, item));
        }
    }
}

fn near_edge(outline: &[Point], p: Point) -> bool {
    let next = outline.iter().cycle().skip(1);
    outline
        .iter()
        .zip(next)
        .any(|(&start, &end)| touches(start, end, p, NEAR))
}

/// A label where wires cross joins them, which nobody can see.
fn check_several_wires(c: &mut Checker, instance: usize) {
    let sheet = c.sheet(instance as u32);
    let mut seen = HashSet::new();
    for (i, label) in sheet.labels.iter().enumerate() {
        if label.kind != LabelKind::Local || !seen.insert(label.at) {
            continue;
        }
        let crosses = |w: &Wire| w.start != label.at && w.end != label.at && touches(w.start, w.end, label.at, 0);
        let wires = sheet.wires.iter().enumerate().filter(|(_, w)| crosses(w));
        let wires: Vec<Spot> = wires
            .map(|(n, _)| (instance as u32, Item::Wire(n as u32)))
            .take(3)
            .collect();
        if wires.len() > 1 {
            let spot = (instance as u32, Item::Label(i as u32));
            let text = format!("{} connects several crossing wires.", sentence(&c.name(spot)));
            c.report(Kind::LabelMultipleWires, [vec![spot], wires].concat(), text);
        }
    }
}

fn check_single_globals(c: &mut Checker) {
    if !c.wants(Kind::SingleGlobalLabel) {
        return;
    }
    let mut uses: BTreeMap<String, Vec<Spot>> = BTreeMap::new();
    for (instance, page) in c.pages.iter().enumerate() {
        for (i, label) in page.sheet().labels.iter().enumerate() {
            if matches!(label.kind, LabelKind::Global(_)) {
                let text = page.shown(Owner::Label(i), &label.text).into_owned();
                uses.entry(text)
                    .or_default()
                    .push((instance as u32, Item::Label(i as u32)));
            }
        }
    }
    for (name, spots) in uses.into_iter().filter(|u| u.1.len() == 1) {
        let text = format!("Global label {name} is used only once.");
        c.report(Kind::SingleGlobalLabel, spots, text);
    }
}

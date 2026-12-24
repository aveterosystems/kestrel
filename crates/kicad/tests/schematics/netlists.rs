//! Parts, units and joined pins against KiCad's netlist.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_kicad::{Node, Tree, load_schematic};

use crate::common::*;
use crate::listed::{Listed, listed};
use crate::report;

#[test]
#[ignore = "needs the corpus and KiCad"]
fn symbols_are_what_kicad_lists() {
    let (folder, sheets) = copied_sheets();
    let refused = Mutex::new(Vec::new());
    let wrong = Mutex::new(BTreeMap::new());
    let (parts, joined) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(&sheets, |path| {
        let name = shown(path.strip_prefix(&folder.0).unwrap());
        let loaded = load_schematic(path).ok();
        let Some((l, netlist)) = loaded.and_then(|l| Some((l, kicad_netlist(path)?))) else {
            refused.lock().unwrap().push(name);
            return;
        };
        let ours = listed(&l);
        let mut off = compare_parts(&ours, &netlist, &parts);
        off.extend(compare_pins(&ours, &netlist, &joined));
        if !off.is_empty() {
            wrong.lock().unwrap().insert(name, off);
        }
    });
    println!("{parts:?} parts and {joined:?} joined pins compared");
    println!("refused: {:?}", refused.into_inner().unwrap());
    // KiCad turns the simulation settings of KiCad 6 into values, which are left as they are here.
    // KiCad 10.0.0 also loses a value when a field differs from it only in case.
    let known = ["legacy_sources.kicad_sch", "issue23952.kicad_sch"];
    report(&wrong.into_inner().unwrap(), &known);
}

fn kicad_netlist(path: &Path) -> Option<Tree> {
    let to = path.with_extension("net");
    let args = [
        "sch",
        "export",
        "netlist",
        "--format",
        "kicadsexpr",
        "-o",
        to.to_str().unwrap(),
        path.to_str().unwrap(),
    ];
    (kicad(&args) && to.exists()).then(|| Tree::read(&to).unwrap())
}

/// The first word of a list, or nothing.
fn text(list: Option<Node>) -> String {
    let word = list.and_then(|n| n.arg(0));
    word.map_or(String::new(), |n| n.text().into_owned())
}

fn words(list: Option<Node>) -> BTreeSet<String> {
    let Some(list) = list else { return BTreeSet::new() };
    list.args().map(|a| a.text().into_owned()).collect()
}

fn compare_parts(ours: &BTreeMap<String, Listed>, netlist: &Tree, compared: &AtomicUsize) -> Vec<String> {
    let (mut off, mut seen) = (Vec::new(), HashSet::new());
    let theirs = netlist.root().get("components").into_iter();
    for c in theirs.flat_map(|c| c.all("comp")) {
        let name = text(c.get("ref"));
        let Some(part) = ours.get(&name) else {
            off.push(format!("{name}: only in KiCad's"));
            continue;
        };
        compared.fetch_add(1, Relaxed);
        off.extend(
            compare_part(&name, part, c)
                .into_iter()
                .map(|what| format!("{name}: {what}")),
        );
        seen.insert(name);
    }
    let only_ours = ours.keys().filter(|n| !seen.contains(*n));
    off.extend(only_ours.map(|n| format!("{n}: only ours")));
    off
}

fn compare_part(name: &str, part: &Listed, theirs: Node) -> Vec<String> {
    let mut off = Vec::new();
    let uuids = words(theirs.get("tstamps"));
    if !uuids.is_subset(&part.uuids) {
        off.push(format!("made of {uuids:?}, ours {:?}", part.uuids));
    }
    for (what, all) in [("value", &part.values), ("footprint", &part.footprints)] {
        let theirs = text(theirs.get(what));
        let unset = |v: &String| v.is_empty() || v == "~" || v.contains("${");
        if !all.contains(&theirs) && !all.iter().any(unset) {
            off.push(format!("{what} {theirs:?}, ours {all:?}"));
        }
    }
    let at = theirs.get("sheetpath").unwrap();
    let at = (text(at.get("names")), text(at.get("tstamps")));
    if !part.sheets.contains(&at) {
        off.push(format!("on {at:?}, ours {:?}", part.sheets));
    }
    let pins_of = |unit: Node| {
        let pins = unit.get("pins").into_iter();
        pins.flat_map(|p| p.all("pin").map(|p| text(p.get("num"))).collect::<Vec<_>>())
            .collect::<BTreeSet<_>>()
    };
    let units: Vec<_> = theirs.get("units").unwrap().all("unit").map(pins_of).collect();
    // Different parts may share a reference that has no number yet.
    if units != part.units && !name.ends_with('?') {
        off.push(format!("units {units:?}, ours {:?}", part.units));
    }
    off
}

/// Every pin that KiCad joins to another has to touch something here.
fn compare_pins(ours: &BTreeMap<String, Listed>, netlist: &Tree, compared: &AtomicUsize) -> Vec<String> {
    let mut off = Vec::new();
    for n in netlist.root().get("nets").into_iter().flat_map(|n| n.all("net")) {
        let nodes: Vec<_> = n
            .all("node")
            .map(|n| (text(n.get("ref")), text(n.get("pin"))))
            .collect();
        for (name, pin) in nodes.iter().filter(|_| nodes.len() > 1) {
            compared.fetch_add(1, Relaxed);
            let Some(part) = ours.get(name) else { continue };
            if !part.touching.contains(pin) && !part.hidden_power.contains(pin) {
                off.push(format!(
                    "{name}: pin {pin} is on {} but touches nothing",
                    text(n.get("name"))
                ));
            }
        }
    }
    off
}

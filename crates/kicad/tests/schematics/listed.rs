//! The parts of a schematic in the form of KiCad's netlist.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ecad_kicad::LoadedSchematic;
use ecad_model::*;

use crate::pins::pins;

/// What KiCad's netlist says of one part, as far as the model has it.
#[derive(Default)]
pub struct Listed {
    pub uuids: BTreeSet<String>,
    pub values: Vec<String>,
    pub footprints: Vec<String>,
    /// The names and the uuids of the sheets it is on.
    pub sheets: Vec<(String, String)>,
    /// The pins of each unit of the library symbol.
    pub units: Vec<BTreeSet<String>>,
    /// The pins that touch something, and those that KiCad joins by name instead.
    pub touching: HashSet<String>,
    pub hidden_power: HashSet<String>,
}

/// Every part by its reference.
pub fn listed(l: &LoadedSchematic) -> BTreeMap<String, Listed> {
    let mut parts = BTreeMap::<String, Listed>::new();
    for i in l.schematic.instances.iter() {
        let sheet = &l.schematic.sheets[i.sheet];
        let path = sheet_path(l, i);
        let spots = things_by_spot(sheet);
        for s in sheet.symbols.iter() {
            let Some(use_) = s.instances.iter().find(|u| u.path == i.path) else {
                continue;
            };
            let Some(def) = s.def.map(|n| &sheet.library[n]) else {
                continue;
            };
            if def.power || !s.on_board || use_.reference.starts_with('#') {
                continue;
            }
            let part = parts.entry(use_.reference.to_string()).or_default();
            part.add_symbol(s, def);
            part.sheets.push(path.clone());
            let placed = Symbol {
                unit: use_.unit,
                ..s.clone()
            };
            part.add_pins(sheet, &placed, &spots);
        }
    }
    parts
}

/// The way down to a sheet by names and by uuids.
fn sheet_path(l: &LoadedSchematic, instance: &SheetInstance) -> (String, String) {
    let (mut names, mut up) = (Vec::new(), instance);
    while let Some(parent) = up.parent {
        names.push(up.name.to_string() + "/");
        up = &l.schematic.instances[parent];
    }
    names.reverse();
    let below = instance.path.splitn(3, '/').nth(2);
    let below = below.map_or(String::new(), |p| format!("{p}/"));
    (format!("/{}", names.concat()), format!("/{below}"))
}

/// How many things that can join have an end on each spot.
fn things_by_spot(sheet: &Sheet) -> HashMap<Point, usize> {
    let mut spots = HashMap::<Point, usize>::new();
    let mut spot = |p: Point| *spots.entry(p).or_default() += 1;
    sheet.wires.iter().flat_map(|w| [w.start, w.end]).for_each(&mut spot);
    sheet.labels.iter().for_each(|l| spot(l.at));
    sheet.junctions.iter().for_each(|j| spot(j.at));
    sheet.children.iter().flat_map(|c| &c.pins).for_each(|p| spot(p.at));
    sheet.bus_entries.iter().flat_map(|e| [e.0, e.1]).for_each(&mut spot);
    for s in sheet.symbols.iter() {
        pins(sheet, s).for_each(|p| spot(s.apply(p.at)));
    }
    spots
}

impl Listed {
    fn add_symbol(&mut self, s: &Symbol, def: &SymbolDef) {
        self.uuids.insert(s.uuid.to_string());
        for p in &s.properties {
            match &*p.name {
                "Value" => self.values.push(p.text.text.to_string()),
                "Footprint" => self.footprints.push(p.text.text.to_string()),
                _ => {}
            }
        }
        let units = def.units.iter().map(|u| u.unit).max().unwrap_or(1).max(1);
        self.units = (1..=units)
            .map(|n| {
                let shown = def.units.iter().filter(|u| u.unit == 0 || u.unit == n);
                shown.flat_map(|u| &u.pins).flat_map(|p| numbers(&p.number)).collect()
            })
            .collect();
    }

    fn add_pins(&mut self, sheet: &Sheet, placed: &Symbol, spots: &HashMap<Point, usize>) {
        for p in pins(sheet, placed) {
            if spots.get(&placed.apply(p.at)).is_some_and(|n| *n > 1) {
                self.touching.extend(numbers(&p.number));
            } else if !p.visible && p.kind == PinKind::PowerIn {
                self.hidden_power.extend(numbers(&p.number));
            }
        }
    }
}

/// The numbers of a pin: `[1-3,5]` stands for four pins on one spot.
fn numbers(number: &str) -> Vec<String> {
    let Some(list) = number.strip_prefix('[').and_then(|n| n.strip_suffix(']')) else {
        return vec![number.to_owned()];
    };
    let mut all = Vec::new();
    for part in list.split(',').map(str::trim) {
        let split = |s: &str| {
            let digits = s.trim_end_matches(|c: char| !c.is_ascii_digit()).len();
            let start = s[..digits].trim_end_matches(|c: char| c.is_ascii_digit()).len();
            (s[..start].to_owned(), s[start..].parse::<u32>().ok())
        };
        match part.split_once('-').map(|(a, b)| (split(a), split(b))) {
            Some(((name, Some(from)), (_, Some(to)))) => all.extend((from..=to).map(|n| format!("{name}{n}"))),
            _ => all.push(part.to_owned()),
        }
    }
    all
}

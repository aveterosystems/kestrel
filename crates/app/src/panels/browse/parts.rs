//! The parts of a design in groups: by the sheet they are drawn on, or by kind for a board without a schematic.

use std::collections::{BTreeMap, HashMap};

use ecad_model::Footprint;
use ecad_nets::property;
use ecad_parts::{Family, what_it_is};
use ecad_text::plain_value;

use crate::{
    design::Design,
    panels::browse::groups::{Entry, Group, Line, Of},
};

/// More small parts of one kind than this are put away in a line.
const FEW: usize = 3;

/// Libraries whose symbols are named for what they draw, so a value of the same name says nothing.
const OF_DRAWINGS: [&str; 5] = ["Device", "Switch", "Jumper", "Mechanical", "Graphic"];

impl Design {
    /// The first symbol of a part. `None` when the schematic does not have it.
    pub(crate) fn symbol_of_part(&self, reference: &str) -> Option<&ecad_model::Symbol> {
        let &(at, symbol) = self.facts.symbols.get(reference)?.first()?;
        let sheet = self.schematic.instances.get(at)?.sheet;
        self.schematic.sheets.get(sheet)?.symbols.get(symbol as usize)
    }

    /// What a part is in plain words, as far as its symbol and its reference say.
    pub(crate) fn what_part_is(&self, part: &Footprint) -> Option<&'static str> {
        let symbol = self.symbol_of_part(part.reference());
        let on_board = || part.properties.iter().find(|p| &*p.name == "Description");
        let about = symbol
            .and_then(|s| property(&s.properties, "Description"))
            .or_else(|| on_board().map(|p| &*p.value));
        what_it_is(symbol.map_or("", |s| &s.id), part.reference(), about.unwrap_or(""))
    }
}

/// Every part once, in the groups of the panel.
pub(super) fn part_groups(design: &Design) -> Vec<Group> {
    if design.facts.sheet_list.is_empty() {
        let group = |(family, entries): (Family, _)| Group::new(family.label(), family.label(), Of::Parts, entries);
        return families(design, &design.facts.part_list)
            .into_iter()
            .map(group)
            .collect();
    }
    let mut on: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for &part in &design.facts.part_list {
        let reference = design.board.footprints[part].reference();
        on.entry(design.sheet_of(reference)).or_default().push(part);
    }
    let mut sheets: Vec<usize> = design.facts.sheet_list.iter().map(|sheet| sheet.at).collect();
    let is_alone = sheets.len() == 1;
    // The top sheet mostly joins the others together, so what is on them goes first.
    sheets.rotate_left(1);
    let mut groups: Vec<Group> = sheets
        .iter()
        .map(|&sheet| {
            let uses = &design.schematic.instances;
            let is_top = uses[sheet].parent.is_none() && !is_alone;
            let name = if is_top { "Top sheet" } else { design.sheet_name(sheet) };
            let parts = on.remove(&Some(sheet)).unwrap_or_default();
            let mut group = sorted(design, &uses[sheet].path, name, Of::Sheet(sheet), &parts);
            let is_same = |other: &&usize| **other != sheet && design.sheet_name(**other) == name;
            if let Some(parent) = uses[sheet].parent.filter(|_| sheets.iter().any(|s| is_same(&s))) {
                group.about = design.sheet_name(parent).to_owned();
            }
            group
        })
        .collect();
    if let Some(parts) = on.remove(&None) {
        groups.push(sorted(design, "board only", "Not in the schematic", Of::Parts, &parts));
    }
    groups
}

fn families(design: &Design, parts: &[usize]) -> BTreeMap<Family, Vec<Entry>> {
    let mut families: BTreeMap<Family, Vec<Entry>> = BTreeMap::new();
    for &part in parts {
        let family = Family::of(design.board.footprints[part].reference());
        families.entry(family).or_default().push(entry(design, part));
    }
    families
}

/// A group with the parts that matter most first, and the many small ones in lines at its end.
fn sorted(design: &Design, key: &str, name: &str, of: Of, parts: &[usize]) -> Group {
    let (many, few): (Vec<_>, Vec<_>) = families(design, parts)
        .into_iter()
        .partition(|(family, entries)| family.is_small() && entries.len() > FEW);
    let entries = few.into_iter().flat_map(|(_, entries)| entries).collect();
    let line = |(family, entries): (Family, Vec<Entry>)| Line {
        key: format!("{key} {}", family.label()),
        name: family.label(),
        entries,
    };
    Group {
        lines: many.into_iter().map(line).collect(),
        ..Group::new(key, name, of, entries)
    }
}

fn entry(design: &Design, part: usize) -> Entry {
    let footprint = &design.board.footprints[part];
    let symbol = design.symbol_of_part(footprint.reference()).map_or("", |s| &s.id);
    Entry {
        id: part as u32,
        name: footprint.reference().to_owned(),
        about: design.what_part_is(footprint).unwrap_or_default().to_owned(),
        value: value_of(footprint.value(), symbol, footprint.reference()),
        whole: footprint.value().to_owned(),
    }
}

/// The value of a part as a designer says it, or nothing where it only repeats what the part is.
fn value_of(value: &str, symbol: &str, reference: &str) -> String {
    let (library, name) = symbol.split_once(':').unwrap_or(("", symbol));
    if value.starts_with("SolderJumper") {
        let state = if value.contains("Bridged") { "closed" } else { "open" };
        return state.to_owned();
    }
    // `Conn_01x04_Pin` has one row of four pins.
    if let Some(size) = value.strip_prefix("Conn_") {
        let size = size.split('_').next().unwrap_or(size);
        let rows = size
            .split_once('x')
            .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
        if let Some((rows, pins)) = rows {
            return format!("{rows} × {pins}");
        }
    }
    let says_nothing = matches!(value, "~" | "TestPoint" | "MountingHole") || value == reference;
    if says_nothing || value == name && OF_DRAWINGS.contains(&library) {
        return String::new();
    }
    let letters = reference
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(reference.len());
    plain_value(value, &reference[..letters])
}

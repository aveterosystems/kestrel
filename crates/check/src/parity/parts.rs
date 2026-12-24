//! The parts a schematic asks for, with their fields, flags and the nets of their pins.
//!
//! Ported from KiCad: eeschema/netlist_exporters/netlist_exporter_xml.cpp, which writes the list
//! that a board is updated from.
//! Copyright (C) 1992-2013 jp.charras at wanadoo.fr
//! Copyright (C) 2013 SoftPLC Corporation, Dick Hollenbeck <dick@softplc.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{BTreeMap, HashMap, HashSet};

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Owner, Page, pins, property, stacked, unescape};

use super::{Part, PartPin};
use crate::erc::FILTERS;

/// One use of one symbol.
#[derive(Clone, Copy)]
struct Use<'a> {
    page: Page<'a>,
    index: usize,
    symbol: &'a Symbol,
    def: &'a SymbolDef,
}

/// Every part that belongs on the board, in the order of the sheets.
pub(super) fn parts(schematic: &Schematic, nets: &Nets) -> Vec<Part> {
    let unconnected = nets.all().filter(|&n| joins_nothing(schematic, nets, n)).collect();
    let gathered = gather(schematic, nets);
    let wanted = gathered.iter().filter(|uses| is_on_board(&uses[0]));
    wanted.map(|uses| part(uses, nets, &unconnected)).collect()
}

/// Whether a net is marked as not connected, and is one of a single pin or of pins that lie on each other.
fn joins_nothing(schematic: &Schematic, nets: &Nets, net: Net) -> bool {
    let items = nets.items(net);
    if !items.iter().any(|i| matches!(i.1, Item::NoConnect(_))) {
        return false;
    }
    let mut all = items.iter().filter_map(|&(at, item)| {
        let Item::Pin(symbol, place) = item else { return None };
        let page = Page::new(schematic, at as usize)?;
        let own = page.sheet().symbols.get(symbol as usize)?;
        let pin = pins(page.sheet(), own, page.unit(own)).nth(place as usize)?;
        Some((page.reference(own), pin))
    });
    let Some((reference, pin)) = all.next() else {
        return true;
    };
    all.all(|(r, p)| r == reference && (p.number == pin.number || (p.at, &p.name) == (pin.at, &pin.name)))
}

/// The symbols of each part, the main one first: the one with the lowest uuid on its first sheet.
fn gather<'a>(schematic: &'a Schematic, nets: &'a Nets) -> Vec<Vec<Use<'a>>> {
    let mut parts: Vec<Vec<Use>> = vec![];
    let mut known: HashMap<String, usize> = HashMap::new();
    for one in uses(schematic, nets) {
        let reference = one.page.reference(one.symbol).to_lowercase();
        // Without a number yet, two symbols are two parts, unless they can be units of one.
        let alone = reference.ends_with('?') && !one.def.units.iter().any(|u| u.unit > 1);
        if let Some(&at) = known.get(&reference).filter(|_| !alone) {
            parts[at].push(one);
        } else {
            known.insert(reference, parts.len());
            parts.push(vec![one]);
        }
    }
    for uses in &mut parts {
        let first = uses[0].page.instance;
        uses.sort_by_key(|u| (u.page.instance != first, u.page.instance, &u.symbol.uuid));
    }
    parts
}

/// Every symbol on every use of a sheet, but not power symbols and flags, which are no parts.
fn uses<'a>(schematic: &'a Schematic, nets: &'a Nets) -> impl Iterator<Item = Use<'a>> {
    let pages = (0..schematic.instances.len()).filter_map(|i| Page::new(schematic, i));
    pages.flat_map(move |page| {
        let nets = Some(nets);
        let page = Page { nets, ..page };
        let symbols = page.sheet().symbols.iter().enumerate();
        symbols.filter_map(move |(index, symbol)| {
            let def = page.sheet().library.get(symbol.def?)?;
            let is_part = !page.reference(symbol).starts_with('#');
            is_part.then_some(Use {
                page,
                index,
                symbol,
                def,
            })
        })
    })
}

/// The child sheets on the way to a use of a sheet.
fn sheets_above<'a>(page: &Page<'a>) -> impl Iterator<Item = &'a ChildSheet> {
    let schematic = page.schematic;
    let mut at = schematic.instances.get(page.instance);
    std::iter::from_fn(move || {
        let own = at?;
        let above = schematic.instances.get(own.parent?)?;
        at = Some(above);
        let uuid = own.path.rsplit('/').next()?;
        let children = &schematic.sheets.get(above.sheet)?.children;
        children.iter().find(|c| *c.uuid == *uuid)
    })
}

fn is_on_board(one: &Use) -> bool {
    one.symbol.on_board && sheets_above(&one.page).all(|s| s.on_board)
}

/// A text of the symbol with its variables filled in.
fn shown<'a>(one: &Use<'a>, text: &'a str) -> String {
    one.page.shown(Owner::Symbol(one.index), text).into_owned()
}

fn part(uses: &[Use], nets: &Nets, unconnected: &HashSet<Net>) -> Part {
    let main = &uses[0];
    let (standard, mut fields) = fields(uses);
    let [value, footprint, datasheet, description] = standard;
    fields.push(("Datasheet".into(), datasheet));
    fields.push(("Description".into(), description));
    let filters = property(&main.def.properties, FILTERS).unwrap_or("");
    Part {
        reference: main.page.reference(main.symbol).to_owned(),
        // What KiCad writes on the board for a part without a value.
        value: if value.is_empty() { "~".into() } else { value },
        footprint,
        filters: filters.split_whitespace().map(str::to_owned).collect(),
        fields,
        not_in_bom: !main.symbol.in_bom || sheets_above(&main.page).any(|s| !s.in_bom),
        not_in_positions: !main.symbol.in_positions,
        do_not_fit: main.symbol.do_not_fit || sheets_above(&main.page).any(|s| s.do_not_fit),
        symbols: uses
            .iter()
            .map(|u| (u.page.instance as u32, Item::Symbol(u.index as u32)))
            .collect(),
        links: uses.iter().map(link).collect(),
        sheet: sheet_name(&main.page),
        sheet_file: main.page.sheet().file.clone(),
        pins: pins_of(uses, nets, unconnected),
    }
}

/// The names of the sheets from the top one down to this.
fn sheet_name(page: &Page) -> String {
    let all = &page.schematic.instances;
    let mut names = vec![];
    let mut at = all.get(page.instance);
    while let Some((own, above)) = at.and_then(|own| Some((own, own.parent?))) {
        names.push(&*own.name);
        at = all.get(above);
    }
    let below: String = names.iter().rev().map(|name| format!("{name}/")).collect();
    format!("/{below}")
}

/// The uuids of the sheets below the top one, then of the symbol.
fn link(one: &Use) -> String {
    let path = &one.page.schematic.instances[one.page.instance].path;
    let below = path
        .trim_start_matches('/')
        .split_once('/')
        .map_or("", |(_, below)| below);
    let slash = if below.is_empty() { "" } else { "/" };
    format!("/{below}{slash}{}", one.symbol.uuid)
}

/// The value, footprint, data sheet and description, and then all other fields. Each comes from
/// the lowest unit that has it.
fn fields(uses: &[Use]) -> ([String; 4], Vec<(String, String)>) {
    const STANDARD: [&str; 4] = ["Value", "Footprint", "Datasheet", "Description"];
    let mut standard: [String; 4] = Default::default();
    let mut others: Vec<(String, String)> = vec![];
    let mut lowest = uses[0].page.unit(uses[0].symbol);
    for one in uses {
        let unit = one.page.unit(one.symbol);
        for (value, name) in standard.iter_mut().zip(STANDARD) {
            let own = property(&one.symbol.properties, name).map_or(String::new(), |t| shown(one, t));
            if !own.is_empty() && (unit < lowest || value.is_empty()) {
                *value = own;
            }
        }
        // shortcut: fields that the symbol marks as private are here too, leave them out once the
        // model says which they are.
        for p in &one.symbol.properties {
            if STANDARD.contains(&&*p.name) || ["Reference", "Component Class"].contains(&&*p.name) {
                continue;
            }
            let (name, value) = (unescape(&p.name), shown(one, &p.text.text));
            match others.iter_mut().find(|o| o.0 == name) {
                Some(other) if unit < lowest => other.1 = value,
                Some(_) => {}
                None => others.push((name, value)),
            }
        }
        lowest = lowest.min(unit);
    }
    (standard, others)
}

/// The pins of all units by number. Where two pins with one number are on two nets, which is
/// reported elsewhere, the first net by name counts.
fn pins_of(uses: &[Use], nets: &Nets, unconnected: &HashSet<Net>) -> Vec<PartPin> {
    let mut all: BTreeMap<String, PartPin> = BTreeMap::new();
    for one in uses.iter().filter(|u| is_on_board(u)) {
        let unit = one.page.unit(one.symbol);
        for (place, pin) in pins(one.page.sheet(), one.symbol, unit).enumerate() {
            let net = nets.net(one.page.instance, Item::Pin(one.index as u32, place as u32));
            let name = net.map_or("", |n| nets.name(n));
            let numbers = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
            for number in numbers {
                let own = PartPin {
                    number: number.clone(),
                    function: pin.name.to_string(),
                    kind: pin.kind,
                    net: name.into(),
                    no_connect: pin.kind == PinKind::NoConnect || net.is_some_and(|n| unconnected.contains(&n)),
                };
                let kept = all.entry(number).or_insert_with(|| own.clone());
                if own.net < kept.net {
                    *kept = own;
                }
            }
        }
    }
    all.into_values().collect()
}

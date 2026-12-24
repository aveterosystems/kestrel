//! What could name the things joined on one sheet: labels, pins of child sheets, and pins of parts.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp and eeschema/sch_pin.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use ecad_model::*;
use ecad_text::unescape;

use super::Graph;
use super::connection::Connection;
use super::subgraph::{Driver, Rank, Subgraph};
use crate::Item;
use crate::names::escape;
use crate::page::{Owner, Page};
use crate::symbol::{pins, property, stacked};

impl<'a> Graph<'a> {
    /// Things that touch, under the best of their names.
    pub(super) fn subgraph(&self, page: Page<'a>, items: Vec<Item>) -> Subgraph {
        let path = &self.paths[page.instance];
        let mut subgraph = Subgraph::new(Connection::new(page.instance, path, false));
        let unconnected = items.iter().any(|&i| says_unconnected(page, i));
        for &item in &items {
            let driver = match item {
                Item::Label(i) => label(page, i),
                Item::SheetPin(i, n) => Some(self.sheet_pin(page, i, n, &mut subgraph)),
                Item::Pin(i, n) => pin(page, i, n, unconnected),
                _ => None,
            };
            if let Some(d) = driver.as_ref().filter(|d| d.rank == Rank::Hierarchical) {
                subgraph.up.push(d.name.clone());
            }
            subgraph.drivers.extend(driver);
        }
        subgraph.items = items;
        subgraph.resolve(path, &self.aliases);
        subgraph
    }

    /// Also notes which sheet it leads down to.
    fn sheet_pin(&self, page: Page<'a>, i: u32, n: u32, subgraph: &mut Subgraph) -> Driver {
        let child = &page.sheet().children[i as usize];
        let pin = &child.pins[n as usize];
        let name = escape(&page.shown(Owner::Child(i as usize), &pin.text));
        if let Some(&below) = self.below.get(&(page.instance, &*child.uuid)) {
            subgraph.down.push((below, name.clone()));
        }
        Driver {
            first: matches!(pin.kind, LabelKind::Hierarchical(PortShape::Output)),
            ..Driver::new(Item::SheetPin(i, n), Rank::SheetPin, name)
        }
    }
}

fn label(page: Page, i: u32) -> Option<Driver> {
    let label = &page.sheet().labels[i as usize];
    let rank = match label.kind {
        LabelKind::Local => Rank::Local,
        LabelKind::Global(_) => Rank::Global,
        LabelKind::Hierarchical(_) => Rank::Hierarchical,
        LabelKind::Directive => return None,
    };
    let name = escape(&page.shown(Owner::Label(i as usize), &label.text));
    Some(Driver::new(Item::Label(i), rank, name))
}

fn pin(page: Page, i: u32, n: u32, unconnected: bool) -> Option<Driver> {
    let (symbol, pin) = find_pin(page, i, n)?;
    let item = Item::Pin(i, n);
    let def = symbol.def.map(|d| &page.sheet().library[d]);
    let power = def.is_some_and(|d| d.power);
    let local = def.is_some_and(|d| d.local);
    if pin.kind == PinKind::PowerIn && (power || !pin.visible) {
        let value = property(&symbol.properties, "Value").unwrap_or("");
        let name = if power {
            escape(&page.shown(Owner::Symbol(i as usize), value))
        } else {
            escape(&unescape(&library_pin(page, symbol, pin).name))
        };
        // Pins of power symbols go before hidden pins of parts.
        let rank = if local { Rank::LocalPower } else { Rank::GlobalPower };
        return Some(Driver {
            first: power,
            ..Driver::new(item, rank, name)
        });
    }
    let not_a_part = |all| property(all, "Reference").is_some_and(|r| r.starts_with('#'));
    let rank = if !symbol.on_board || def.is_some_and(|d| not_a_part(&d.properties)) {
        Rank::None
    } else if not_a_part(&symbol.properties) {
        return None;
    } else {
        Rank::Pin
    };
    Some(Driver {
        alone: Some(pin_name(page, symbol, pin, true)),
        ..Driver::new(item, rank, pin_name(page, symbol, pin, unconnected))
    })
}

fn says_unconnected(page: Page, item: Item) -> bool {
    match item {
        Item::NoConnect(_) => true,
        Item::Pin(i, n) => find_pin(page, i, n).is_some_and(|(_, p)| p.kind == PinKind::NoConnect),
        _ => false,
    }
}

fn find_pin<'a>(page: Page<'a>, symbol: u32, n: u32) -> Option<(&'a Symbol, &'a PinDef)> {
    let s = page.sheet().symbols.get(symbol as usize)?;
    Some((s, pins(page.sheet(), s, page.unit(s)).nth(n as usize)?))
}

/// The pin before another function was chosen for it, which is what names nets.
fn library_pin<'a>(page: Page<'a>, symbol: &'a Symbol, p: &'a PinDef) -> &'a PinDef {
    let library = &page.sheet().library;
    let plain = symbol.def.and_then(|d| library.get(library.get(d)?.plain?));
    let mut pins = plain.into_iter().flat_map(|d| d.units.iter().flat_map(|u| &u.pins));
    pins.find(|o| o.number == p.number).unwrap_or(p)
}

/// What a net is called when only a pin names it.
fn pin_name(page: Page, symbol: &Symbol, p: &PinDef, alone: bool) -> String {
    let alone = alone || p.kind == PinKind::NoConnect;
    let start = if alone { "unconnected-(" } else { "Net-(" };
    let name = unescape(&library_pin(page, symbol, p).name);
    let pad = stacked(&p.number).map_or_else(|| p.number.to_string(), |all| all[0].clone());
    let reference = page.reference(symbol);
    if reference.ends_with('?') {
        // KiCad adds a hash of the uuid here. Anything that tells symbols apart does.
        let id = symbol.uuid.split('-').next().unwrap_or("");
        return format!("{start}{reference}-{id}-Pad{pad})");
    }
    let pad = escape(&pad);
    if name.is_empty() || *name == *p.number {
        return format!("{start}{reference}-Pad{pad})");
    }
    let twin = |o: &PinDef| o.name == p.name && o.number != p.number && alone == (o.kind == PinKind::NoConnect);
    let several = pins(page.sheet(), symbol, page.unit(symbol)).any(twin);
    let whole = page.full_reference(symbol);
    let name = escape(&name);
    if alone || several {
        format!("{start}{whole}-{name}-Pad{pad})")
    } else {
        format!("{start}{whole}-{name})")
    }
}

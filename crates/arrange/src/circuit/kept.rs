//! What has to be the same after everything was only put somewhere else: the name of each net, which the board goes by,
//! and all that the sheet says.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page, net_short};

use super::joins::each_pin;
use super::names::given;
use super::{PinKey, Who};
use crate::Error;
use crate::drawing::unfit;
use crate::symbols::Reach;

/// A schematic as it was.
pub(crate) struct Kept {
    /// The name of the net of each pin.
    nets: HashMap<PinKey, String>,
    names: BTreeSet<(Arc<str>, Reach)>,
    crosses: usize,
    /// The names of the nets in each rule area.
    areas: Vec<BTreeSet<String>>,
}

impl Kept {
    /// What `page` says, and the nets of its whole schematic.
    pub fn of(page: &Page, nets: &Nets) -> Self {
        let mut names_of = HashMap::new();
        each_pin(page.schematic, |key, item| {
            if let Some(net) = nets.net(key.instance as usize, item) {
                names_of.insert(key, nets.name(net).to_owned());
            }
        });
        Self {
            nets: names_of,
            names: names(page, nets),
            crosses: page.sheet().no_connects.len(),
            areas: areas(page, nets),
        }
    }

    /// Refuses a schematic in which something has another name or is missing.
    pub fn check(&self, page: &Page, nets: &Nets) -> Result<(), Error> {
        let mut changed: BTreeSet<(String, String)> = BTreeSet::new();
        each_pin(page.schematic, |key, item| {
            let now = nets.net(key.instance as usize, item).map(|net| nets.name(net));
            let was = self.nets.get(&key).map(|name| &**name);
            if now != was
                && let Some(part) = part_of(page.schematic, &key, item)
            {
                changed.insert((was.unwrap_or_default().to_owned(), part));
            }
        });
        if let Some((net, _)) = changed.first() {
            let parts: Vec<&str> = changed.iter().filter(|one| one.0 == *net).map(|one| &*one.1).collect();
            return unfit(renamed(net, &parts));
        }
        let now = names(page, nets);
        let is_said = |name: &Arc<str>| now.iter().any(|other| other.0 == *name);
        let lost = self.names.difference(&now);
        let mut lost = lost.filter(|(name, reach)| *reach != Reach::Sheet || !is_said(name));
        if let Some((name, _)) = lost.next() {
            return unfit(format!(
                "Couldn't keep the name {name}. Take it off its net first, or select fewer parts."
            ));
        }
        if page.sheet().no_connects.len() < self.crosses {
            return unfit("Couldn't keep every no-connect mark. Delete those on pins that are joined first.");
        }
        if self.areas != areas(page, nets) {
            return unfit("Couldn't keep the same nets in the rule area. Lock the parts in and beside it first.");
        }
        Ok(())
    }
}

/// The nets with a pin or a wire in each rule area.
// shortcut: takes the box around an area, until somebody has one that isn't a rectangle and is refused for it.
fn areas(page: &Page, nets: &Nets) -> Vec<BTreeSet<String>> {
    let sheet = page.sheet();
    let outlines = sheet.rule_areas.iter().filter_map(|&n| sheet.shapes.get(n as usize));
    let boxes = outlines.map(|shape| {
        let mut around = Rect::EMPTY;
        shape.kind.clone().each_point(|p| around.add(*p));
        around
    });
    let wires = sheet.wires.iter().enumerate();
    let wires = wires.map(|(n, wire)| (Item::Wire(n as u32), Rect::around([wire.start, wire.end])));
    let pins = sheet.symbols.iter().enumerate().flat_map(|(n, symbol)| {
        let pins = ecad_nets::pins(sheet, symbol, page.unit(symbol)).enumerate();
        pins.map(move |(pin, at)| (Item::Pin(n as u32, pin as u32), Rect::around([symbol.apply(at.at)])))
    });
    let all: Vec<(Item, Rect)> = wires.chain(pins).collect();
    let within = |area: Rect| {
        let here = all.iter().filter(|(_, room)| room.intersects(&area));
        let here = here.filter_map(|(item, _)| nets.net(page.instance, *item));
        here.map(|net| nets.name(net).to_owned()).collect()
    };
    boxes.map(within).collect()
}

/// Everything on a sheet that names a net.
fn names(page: &Page, nets: &Nets) -> BTreeSet<(Arc<str>, Reach)> {
    let here = nets
        .groups()
        .iter()
        .filter(|group| group.instance as usize == page.instance);
    let here: BTreeSet<Net> = here.map(|group| group.net).collect();
    let all = here.into_iter().flat_map(|net| given(page, nets, net));
    all.filter_map(|one| Some((one.name, one.flag?.reach()))).collect()
}

/// The reference of the part of a pin.
fn part_of(schematic: &Schematic, key: &PinKey, item: Item) -> Option<String> {
    let page = Page::new(schematic, key.instance as usize)?;
    let Item::Pin(symbol, _) = item else { return None };
    matches!(key.who, Who::Old(_)).then(|| page.reference(&page.sheet().symbols[symbol as usize]).to_owned())
}

fn renamed(net: &str, parts: &[&str]) -> String {
    // A net that only its pins name has parentheses in it.
    let is_nameless = net.is_empty() || net.contains("-(");
    match parts {
        [one, other, ..] if is_nameless => {
            format!("Couldn't keep the wire between {one} and {other}. Put a label on it first.")
        }
        [one, ..] if is_nameless => format!("Couldn't keep the wire at {one}. Put a label on it first."),
        _ => format!(
            "Couldn't keep the wire of {}. Put a label on it here first.",
            net_short(net)
        ),
    }
}

//! What the whole schematic still lacks after a step, so that a circuit can be drawn a block at a time and nobody has to
//! remember what the other blocks wait for.

use std::collections::{BTreeMap, BTreeSet};

use ecad_model::{LabelKind, PinKind, Point, Schematic};
use ecad_nets::{Item, Net, Nets, Page, is_ground, net_short, pins, unescape};

use crate::{names, words::listed};

/// So many names are told of each kind.
const MOST: usize = 12;
/// A part with more open pins than this is told by their number.
const FEW: usize = 4;

/// A line for the nets that go on on a sheet that doesn't have them yet, one for nets that nobody named, and one for pins
/// that nothing was said of.
pub(super) fn still_open(schematic: &Schematic) -> Vec<String> {
    let nets = Nets::build(schematic);
    let waiting = waiting(schematic, &nets).map(|all| format!("Named for all sheets, but on one so far: {all}"));
    let nameless = nameless(schematic, &nets)
        .map(|all| format!("Nets without a name. Give each one in nets, with one of its pins: {all}"));
    let open = open_pins(schematic, &nets).map(|all| format!("Pins neither joined nor in unused yet: {all}"));
    let first = beside_pins(schematic).into_iter().chain(waiting);
    first.chain(nameless).chain(open).collect()
}

/// Names for all sheets that others have as the pins of a block diagram. Those don't join each other by themselves.
fn beside_pins(schematic: &Schematic) -> Option<String> {
    let labels = || schematic.sheets.iter().flat_map(|sheet| sheet.labels.iter());
    let named = |is_it: fn(LabelKind) -> bool| -> BTreeSet<String> {
        let its = labels().filter(|label| is_it(label.kind));
        its.map(|label| unescape(&label.text)).collect()
    };
    let by_pins = named(|kind| matches!(kind, LabelKind::Hierarchical(_)));
    let by_name = named(|kind| matches!(kind, LabelKind::Global(_)));
    let mut both: Vec<&String> = by_name.intersection(&by_pins).collect();
    both.sort_by(|a, b| names::by_name(a, b));
    (!both.is_empty()).then(|| {
        format!(
            "Not joined to the other sheets until draw_block_diagram is called again: {}",
            listed(both, MOST)
        )
    })
}

/// Nets with a label for all sheets that only one sheet has. Ground has one where there is no symbol for it, and waits
/// for nobody.
fn waiting(schematic: &Schematic, nets: &Nets) -> Option<String> {
    let is_global = |&(instance, item): &(u32, Item)| {
        let Item::Label(at) = item else { return false };
        let page = Page::new(schematic, instance as usize);
        let label = page.and_then(|page| page.sheet().labels.get(at as usize));
        label.is_some_and(|label| matches!(label.kind, LabelKind::Global(_)))
    };
    let mut by_sheet: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for net in nets.all().filter(|net| !is_ground(nets.name(*net))) {
        let items = nets.items(net);
        let Some(&(sheet, _)) = items.iter().find(|item| is_global(item)) else {
            continue;
        };
        if items.iter().all(|(instance, _)| *instance == sheet) {
            by_sheet.entry(sheet).or_default().push(net_short(nets.name(net)));
        }
    }
    let on_sheet = |(sheet, mut all): (u32, Vec<String>)| {
        all.sort_by(|a, b| names::by_name(a, b));
        format!("{} on {}", listed(all, MOST), schematic.instances[sheet as usize].name)
    };
    let all: Vec<String> = by_sheet.into_iter().map(on_sheet).collect();
    (!all.is_empty()).then(|| all.join("; "))
}

/// Nets of several parts that only a pin gives a name, each by two of its pins, such as "D1.2 to R3.1".
fn nameless(schematic: &Schematic, nets: &Nets) -> Option<String> {
    let pin_of = |&(instance, item): &(u32, Item)| {
        let Item::Pin(symbol, pin) = item else { return None };
        let page = Page::new(schematic, instance as usize)?;
        let symbol = page.sheet().symbols.get(symbol as usize)?;
        let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(pin as usize)?;
        Some(format!("{}.{}", page.reference(symbol), pin.number)).filter(|pin| !pin.starts_with('#'))
    };
    let made_up = nets.all().filter(|net| nets.name(*net).starts_with("Net-("));
    let ends = made_up.filter_map(|net| {
        let mut all: Vec<String> = nets.items(net).iter().filter_map(pin_of).collect();
        all.sort_by(|a, b| names::by_name(a, b));
        Some(format!("{} to {}", all.first()?, all.last().filter(|_| all.len() > 1)?))
    });
    let mut ends: Vec<String> = ends.collect();
    ends.sort_by(|a, b| names::by_name(a, b));
    (!ends.is_empty()).then(|| listed(ends, MOST))
}

/// Such as "U1 312 pins, U2.4, U2.5".
fn open_pins(schematic: &Schematic, nets: &Nets) -> Option<String> {
    let mut by_part: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let pages = (0..schematic.instances.len()).filter_map(|at| Page::new(schematic, at));
    for page in pages {
        let symbols = (0..).zip(page.sheet().symbols.iter());
        for (at, symbol) in symbols.filter(|(_, symbol)| !page.reference(symbol).starts_with('#')) {
            let all = (0..).zip(pins(page.sheet(), symbol, page.unit(symbol)));
            let open = all.filter(|(k, pin)| {
                let net = nets.net(page.instance, Item::Pin(at, *k));
                pin.visible && pin.kind != PinKind::NoConnect && net.is_none_or(|net| is_alone(schematic, nets, net))
            });
            let its = by_part.entry(page.reference(symbol)).or_default();
            its.extend(open.map(|(_, pin)| pin.number.to_string()));
        }
    }
    by_part
        .values_mut()
        .for_each(|open| open.sort_by(|a, b| names::by_name(a, b)));
    let mut parts: Vec<_> = by_part.into_iter().filter(|(_, open)| !open.is_empty()).collect();
    parts.sort_by(|a, b| names::by_name(a.0, b.0));
    let said = parts.into_iter().flat_map(|(part, open)| match open.len() {
        0..=FEW => open.iter().map(|pin| format!("{part}.{pin}")).collect(),
        many => vec![format!("{part} {many} pins")],
    });
    let said: Vec<String> = said.collect();
    (!said.is_empty()).then(|| listed(said, MOST))
}

/// Whether a net is no more than one pin, or several at the very same place of one symbol, that nobody marked or named.
fn is_alone(schematic: &Schematic, nets: &Nets, net: Net) -> bool {
    let mut first: Option<(u32, u32, Point)> = None;
    nets.items(net).iter().all(|&(instance, item)| match item {
        Item::Pin(symbol, pin) => {
            let page = Page::new(schematic, instance as usize);
            let place = page.and_then(|page| {
                let of = page.sheet().symbols.get(symbol as usize)?;
                Some(pins(page.sheet(), of, page.unit(of)).nth(pin as usize)?.at)
            });
            let this = place.map(|at| (instance, symbol, at));
            let is_same = first.is_none() || first == this;
            first = this;
            is_same
        }
        Item::NoConnect(_) | Item::Label(_) | Item::SheetPin(..) => false,
        _ => true,
    })
}

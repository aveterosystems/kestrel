//! Which pins are joined, by our own reckoning and by KiCad's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_kicad::Tree;
use ecad_model::*;
use ecad_nets::{Item, Nets, Page, net_changes, pins, stacked};

use super::common::*;

/// What is on each net, by the pins that are on the board.
pub type Netlist = BTreeMap<String, BTreeSet<(String, String)>>;

pub fn ours(s: &Schematic) -> Netlist {
    let nets = Nets::build(s);
    let mut all = Netlist::new();
    for net in nets.all() {
        for &(instance, item) in nets.items(net) {
            let Item::Pin(symbol, pin) = item else { continue };
            let page = Page::new(s, instance as usize).unwrap();
            let symbol = &page.sheet().symbols[symbol as usize];
            let reference = page.reference(symbol);
            if reference.starts_with('#') || !symbol.on_board {
                continue;
            }
            let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(pin as usize).unwrap();
            let pads = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
            let on_net = all.entry(nets.name(net).to_owned()).or_default();
            on_net.extend(pads.into_iter().map(|p| (reference.to_owned(), p)));
        }
    }
    all
}

pub fn theirs(path: &Path) -> Option<Netlist> {
    let to = path.with_extension("net");
    let args = ["sch", "export", "netlist", "--format", "kicadsexpr", "-o"];
    if !kicad(&[&args[..], &[to.to_str().unwrap(), path.to_str().unwrap()]].concat()) {
        return None;
    }
    let tree = Tree::read(&to).ok()?;
    let mut all = Netlist::new();
    let text = |n: ecad_kicad::Node| n.arg(0).map(|a| a.text().into_owned()).unwrap_or_default();
    for net in tree.root().get("nets")?.children() {
        let Some(name) = net.get("name") else { continue };
        let pads = all.entry(text(name)).or_default();
        for node in net.all("node") {
            pads.insert((text(node.get("ref")?), text(node.get("pin")?)));
        }
    }
    Some(all)
}

pub type Joined = BTreeSet<BTreeSet<(String, String)>>;

/// The pins that are joined, whatever the nets are called. Pins alone on a net do not count.
pub fn joined(netlist: &Netlist) -> Joined {
    netlist.values().filter(|p| p.len() > 1).cloned().collect()
}

/// The parts of every net by the uuids of the symbols, so that numbering changes nothing here.
pub fn nets_by_uuid(s: &Schematic) -> BTreeSet<BTreeSet<(u32, String, u32)>> {
    let nets = Nets::build(s);
    let mut all = BTreeSet::new();
    for net in nets.all() {
        let pins = nets.items(net).iter().filter_map(|&(on, item)| {
            let Item::Pin(n, pin) = item else { return None };
            let sheet = &s.sheets[s.instances[on as usize].sheet];
            Some((on, sheet.symbols[n as usize].uuid.to_string(), pin))
        });
        let pins: BTreeSet<_> = pins.collect();
        if pins.len() > 1 {
            all.insert(pins);
        }
    }
    all
}

/// The same schematic without two things that KiCad 10.0.0 has trouble with: parts without a number, which it does
/// not tell apart, and labels in the middle of wires.
pub fn plain_to_kicad(s: &Schematic) -> Schematic {
    broken_at_labels(&Command::Number(Numbering::default()).on(s).unwrap().schematic)
}

/// The same schematic with wires broken at labels, since KiCad 10.0.0 does not always join a label in the middle of a
/// wire that has another label too.
pub fn broken_at_labels(s: &Schematic) -> Schematic {
    let mut plain = s.clone();
    for sheet in Arc::make_mut(&mut plain.sheets) {
        let sheet = Arc::make_mut(sheet);
        let (wires, made) = (Arc::make_mut(&mut sheet.wires), Arc::make_mut(&mut sheet.made));
        for label in sheet.labels.iter() {
            for n in 0..wires.len() {
                let (start, end, at) = (wires[n].start, wires[n].end, label.at);
                if [start, end].contains(&at) || !ecad_nets::touches(start, end, at, 0) {
                    continue;
                }
                wires[n].end = at;
                wires.push(Wire {
                    start: at,
                    end,
                    src: Some(MADE + made.len() as u32),
                    ..wires[n].clone()
                });
                made.push(None);
            }
        }
    }
    plain
}

/// The nets that differ, and the wires that do.
pub fn what_changed(before: &Schematic, after: &Outcome) -> String {
    let (old, new) = (Nets::build(before), Nets::build(&after.schematic));
    let mut text = String::new();
    for change in net_changes((before, &old), (&after.schematic, &new)) {
        let was: Vec<_> = change.before.iter().map(|&n| old.name(n)).collect();
        let is: Vec<_> = change.after.iter().map(|&n| new.name(n)).collect();
        text += &format!("\n    {was:?} became {is:?}");
    }
    let steps = |p: Point| (p.x as f64 / 1.27e6, p.y as f64 / 1.27e6);
    let ends = |s: &Schematic| -> BTreeSet<String> {
        let wires = after
            .change
            .touched
            .iter()
            .flat_map(|&n| s.sheets[n as usize].wires.iter());
        wires
            .map(|w| format!("{:?}-{:?}", steps(w.start), steps(w.end)))
            .collect()
    };
    let (was, is) = (ends(before), ends(&after.schematic));
    text += &format!("\n    wires {:?}", was.difference(&is).collect::<Vec<_>>());
    text + &format!("\n    now   {:?}", is.difference(&was).collect::<Vec<_>>())
}

/// Whether something that moved without its wires is joined to what it was not joined to before.
pub fn lands_on_others(before: &Schematic, after: &Schematic, items: &[SheetItem]) -> bool {
    let sheet = items[0].sheet as usize;
    let (old, new) = (&before.sheets[sheet], &after.sheets[sheet]);
    let places = |s: &Sheet| -> Vec<Point> {
        let symbols = s.symbols.iter().flat_map(|y| {
            let units = y.instances.iter().map(|i| i.unit).chain([y.unit]);
            units
                .flat_map(|u| pins(s, y, u).map(|p| y.apply(p.at)).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        });
        let wires = s.wires.iter().flat_map(|w| [w.start, w.end]);
        let labels = s.labels.iter().map(|l| l.at).chain(s.no_connects.iter().copied());
        let entries = s.bus_entries.iter().flat_map(|e| [e.0, e.1]);
        let pins = s.children.iter().flat_map(|c| c.pins.iter().map(|p| p.at));
        let dots = s.junctions.iter().map(|j| j.at);
        symbols
            .chain(wires)
            .chain(labels)
            .chain(entries)
            .chain(pins)
            .chain(dots)
            .collect()
    };
    let known: BTreeSet<Point> = places(old).into_iter().collect();
    let now = places(new);
    let on_wire = |p: &Point, s: &Sheet| s.wires.iter().any(|w| ecad_nets::touches(w.start, w.end, *p, 0));
    let mut fresh = now.iter().filter(|p| !known.contains(p));
    let taken = fresh.any(|p| on_wire(p, old));
    // Two new contacts on one old one, or a place that something else has.
    let moved = now.iter().zip(places(old)).filter(|(a, b)| **a != *b).map(|(a, _)| *a);
    let stay: BTreeSet<Point> = places(old)
        .into_iter()
        .zip(&now)
        .filter(|(a, b)| *a == **b)
        .map(|(a, _)| a)
        .collect();
    taken || now.len() != places(old).len() || moved.into_iter().any(|p| stay.contains(&p))
}

/// Whether a dot would join a wire. Moved without its wires a dot goes away again, so its place is looked up here.
pub fn dot_lands_on_wire(before: &Schematic, items: &[SheetItem], by: Point) -> bool {
    items.iter().any(|&SheetItem { sheet, item }| {
        let Item::Junction(n) = item else { return false };
        let sheet = &before.sheets[sheet as usize];
        let to = sheet.junctions[n as usize].at + by;
        sheet.wires.iter().any(|w| ecad_nets::touches(w.start, w.end, to, 0))
    })
}

/// The items with the entries on the buses among them, which go along.
pub fn with_entries(s: &Schematic, items: &[SheetItem]) -> Vec<SheetItem> {
    let on = |bus: &Wire, p: Point| bus.kind == WireKind::Bus && ecad_nets::touches(bus.start, bus.end, p, 0);
    let mut all = items.to_vec();
    for &SheetItem { sheet, item } in items {
        let Item::Wire(n) = item else { continue };
        let one = &s.sheets[sheet as usize];
        let bus = &one.wires[n as usize];
        let entries = one
            .bus_entries
            .iter()
            .zip(0..)
            .filter(|(e, _)| on(bus, e.0) || on(bus, e.1));
        all.extend(entries.map(|(_, n)| SheetItem {
            sheet,
            item: Item::BusEntry(n),
        }));
    }
    all
}

/// How many ends of wires lie on a bus and ends of buses on a wire, with no entry between, or on the middle of
/// one of their own kind without a dot. KiCad does not always take those for what they look like.
pub fn clashes(s: &Schematic) -> usize {
    let on_sheet = |sheet: &Arc<Sheet>| {
        let dots: BTreeSet<Point> = sheet.junctions.iter().map(|j| j.at).collect();
        let ends = sheet.wires.iter().flat_map(|w| [(w.kind, w.start), (w.kind, w.end)]);
        let meets = |kind: WireKind, end: Point, w: &Wire| {
            let is_on = ecad_nets::touches(w.start, w.end, end, 0);
            is_on && (w.kind != kind || (![w.start, w.end].contains(&end) && !dots.contains(&end)))
        };
        ends.filter(|&(kind, end)| sheet.wires.iter().any(|w| meets(kind, end, w)))
            .count()
    };
    s.sheets.iter().map(on_sheet).sum()
}

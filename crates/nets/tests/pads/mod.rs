//! The pads on every net, as we find them and as KiCad does.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ecad_kicad::Tree;
use ecad_model::Schematic;
use ecad_nets::{Item, Nets, Page, pins, stacked};

/// The pads on every net that has any, as KiCad lists them.
pub type Netlist = BTreeMap<String, BTreeSet<(String, String)>>;

pub fn ours(s: &Schematic, nets: &Nets) -> Netlist {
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
            let name = nets.name(net).to_owned();
            all.entry(name)
                .or_default()
                .extend(pads.into_iter().map(|p| (reference.to_owned(), p)));
        }
    }
    all
}

pub fn theirs(path: &Path) -> Option<Netlist> {
    let tree = Tree::read(path).ok()?;
    let mut all = Netlist::new();
    for net in tree.root().get("nets")?.children() {
        let Some(name) = net.get("name") else { continue };
        let text = |n: ecad_kicad::Node| n.arg(0).map(|a| a.text().into_owned()).unwrap_or_default();
        let pads = all.entry(text(name)).or_default();
        for node in net.all("node") {
            pads.insert((text(node.get("ref")?), text(node.get("pin")?)));
        }
    }
    Some(all)
}

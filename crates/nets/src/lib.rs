//! What joins what in a schematic, under the names KiCad gives.
//!
//! [`Nets::build`] follows KiCad's own rules through wires, junctions, pins, labels, power
//! symbols, buses and sheets, so a net here has the name it has on the board. It needs no
//! graphics card and no window: build it off the interface thread whenever the schematic changes.

mod bus;
mod graph;
mod words;

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::Schematic;

pub use bus::unescape;
pub use words::{Owner, Page, bodies, pins, property, stacked};

/// Something on a sheet, by its place in the lists of [`ecad_model::Sheet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Symbol(u32),
    /// A symbol, and the pin's place in [`pins`].
    Pin(u32, u32),
    /// A symbol and one of its properties.
    Field(u32, u32),
    /// A wire or a bus.
    Wire(u32),
    Junction(u32),
    NoConnect(u32),
    BusEntry(u32),
    Label(u32),
    /// A child sheet.
    Sheet(u32),
    /// A child sheet and one of its pins.
    SheetPin(u32, u32),
    Shape(u32),
    Text(u32),
}

/// A net of the schematic. Not a place in [`ecad_model::Board::nets`]: the name is what the two
/// have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Net(pub u32);

#[derive(Debug)]
struct Named {
    /// Empty when nothing on it gives it a name.
    name: Arc<str>,
    /// By sheet use.
    items: Vec<(u32, Item)>,
    /// The nets a bus carries.
    members: Vec<Net>,
}

/// Every net and bus of a project.
#[derive(Debug, Default)]
pub struct Nets {
    nets: Vec<Named>,
    /// For every use of a sheet.
    of: Vec<HashMap<Item, Net>>,
    by_name: HashMap<Arc<str>, Net>,
}

impl Nets {
    pub fn build(schematic: &Schematic) -> Self {
        let mut all = Self {
            of: vec![HashMap::new(); schematic.instances.len()],
            ..Self::default()
        };
        let groups = graph::build(schematic);
        for g in &groups {
            let next = Net(all.nets.len() as u32);
            let net = if g.name.is_empty() {
                next
            } else {
                *all.by_name.entry(g.name.as_str().into()).or_insert(next)
            };
            if net == next {
                all.nets.push(Named {
                    name: g.name.as_str().into(),
                    items: vec![],
                    members: vec![],
                });
            }
            all.nets[net.0 as usize]
                .items
                .extend(g.items.iter().map(|&i| (g.instance as u32, i)));
            all.of[g.instance].extend(g.items.iter().map(|&i| (i, net)));
        }
        for g in &groups {
            let Some(&bus) = all.by_name.get(g.name.as_str()) else {
                continue;
            };
            for m in g.members.iter().filter_map(|m| all.by_name.get(m.as_str())) {
                let members = &mut all.nets[bus.0 as usize].members;
                if !members.contains(m) {
                    members.push(*m);
                }
            }
        }
        all
    }

    /// The net or bus something is on, in one use of its sheet. Wires that lead nowhere have a
    /// net of their own without a name.
    pub fn net(&self, instance: usize, item: Item) -> Option<Net> {
        self.of.get(instance)?.get(&item).copied()
    }

    /// As on the board, such as `/power/VIN`. Show it through [`unescape`].
    pub fn name(&self, net: Net) -> &str {
        self.nets.get(net.0 as usize).map_or("", |n| &n.name)
    }

    pub fn named(&self, name: &str) -> Option<Net> {
        self.by_name.get(name).copied()
    }

    pub fn all(&self) -> impl Iterator<Item = Net> + use<> {
        (0..self.nets.len() as u32).map(Net)
    }

    /// Everything on a net, with the use of the sheet it is on.
    pub fn items(&self, net: Net) -> &[(u32, Item)] {
        self.nets.get(net.0 as usize).map_or(&[], |n| &n.items)
    }

    /// The nets a bus carries, as far as something is on them. Empty for an ordinary net.
    pub fn members(&self, bus: Net) -> &[Net] {
        self.nets.get(bus.0 as usize).map_or(&[], |n| &n.members)
    }
}

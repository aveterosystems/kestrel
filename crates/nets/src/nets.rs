//! Every net of a project, by name and by what is on it.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::Schematic;

use crate::graph::{self, Group};
use crate::item::Item;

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
    /// Finds every net of a schematic.
    pub fn build(schematic: &Schematic) -> Self {
        let mut all = Self {
            of: vec![HashMap::new(); schematic.instances.len()],
            ..Self::default()
        };
        let groups = graph::build(schematic);
        for group in &groups {
            all.add(group);
        }
        for group in &groups {
            all.add_members(group);
        }
        all
    }

    /// Groups of one name are one net.
    fn add(&mut self, group: &Group) {
        let next = Net(self.nets.len() as u32);
        let net = if group.name.is_empty() {
            next
        } else {
            *self.by_name.entry(group.name.as_str().into()).or_insert(next)
        };
        if net == next {
            self.nets.push(Named {
                name: group.name.as_str().into(),
                items: vec![],
                members: vec![],
            });
        }
        let items = group.items.iter();
        self.nets[net.0 as usize]
            .items
            .extend(items.clone().map(|&i| (group.instance as u32, i)));
        self.of[group.instance].extend(items.map(|&i| (i, net)));
    }

    fn add_members(&mut self, group: &Group) {
        let Some(&bus) = self.by_name.get(group.name.as_str()) else {
            return;
        };
        let members = &mut self.nets[bus.0 as usize].members;
        for net in group.members.iter().filter_map(|m| self.by_name.get(m.as_str())) {
            if !members.contains(net) {
                members.push(*net);
            }
        }
    }

    /// The net or bus something is on, in one use of its sheet. Wires that lead nowhere have a
    /// net of their own without a name.
    pub fn net(&self, instance: usize, item: Item) -> Option<Net> {
        self.of.get(instance)?.get(&item).copied()
    }

    /// As on the board, such as `/power/VIN`. Show it through [`unescape`](crate::unescape).
    pub fn name(&self, net: Net) -> &str {
        self.nets.get(net.0 as usize).map_or("", |n| &n.name)
    }

    /// The net or bus with exactly this name.
    pub fn named(&self, name: &str) -> Option<Net> {
        self.by_name.get(name).copied()
    }

    /// Every net and bus there is.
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

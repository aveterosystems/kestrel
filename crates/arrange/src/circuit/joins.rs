//! Which pins belong together in the end.
//!
//! It starts from the nets of the schematic as it is, takes out the pins that are cut, and joins what is asked for.
//! The drawing is made from this, and in the end the nets of the drawn schematic have to agree with it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{PinKind, Schematic};
use ecad_nets::{Item, Net, Nets, Page, pins};

use crate::Error;
use crate::drawing::unfit;

/// A part, by something that stays when it is moved.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Who {
    /// The uuid of a symbol that was there.
    Old(Arc<str>),
    /// A place in the parts of the request, and a unit.
    New(usize, u32),
}

/// A pin on one use of a sheet, by its place in [`ecad_nets::pins`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct PinKey {
    pub instance: u32,
    pub who: Who,
    pub pin: u32,
}

/// Sets of pins that are or shall be joined.
#[derive(Clone, Debug)]
pub(crate) struct Joins {
    parents: Vec<usize>,
    pins: HashMap<PinKey, usize>,
    /// Names that nothing had before, on one use of the sheet or everywhere.
    names: HashMap<(Option<u32>, Arc<str>), usize>,
}

impl Joins {
    /// The pins as they are joined in a schematic, but for those that are cut.
    pub fn of(schematic: &Schematic, nets: &Nets, cut: &HashSet<PinKey>) -> Self {
        let mut joins = Self {
            parents: (0..nets.all().count()).collect(),
            pins: HashMap::new(),
            names: HashMap::new(),
        };
        each_pin(schematic, |key, item| {
            let net = nets.net(key.instance as usize, item).filter(|_| !cut.contains(&key));
            let node = net.map_or_else(|| joins.new_node(), |net| net.0 as usize);
            joins.pins.insert(key, node);
        });
        joins
    }

    fn new_node(&mut self) -> usize {
        self.parents.push(self.parents.len());
        self.parents.len() - 1
    }

    pub fn add_pin(&mut self, key: PinKey) {
        let node = self.new_node();
        self.pins.insert(key, node);
    }

    /// The place of a name that no net had. `instance` is `None` for one that holds on every sheet.
    pub fn name(&mut self, instance: Option<u32>, name: &Arc<str>) -> usize {
        if let Some(&node) = self.names.get(&(instance, name.clone())) {
            return node;
        }
        let node = self.new_node();
        self.names.insert((instance, name.clone()), node);
        node
    }

    /// The names nothing had before that are in the set of a node.
    pub fn new_names(&self, root: usize) -> Vec<Arc<str>> {
        let here = self.names.iter().filter(|(_, node)| self.root(**node) == root);
        let mut names: Vec<_> = here.map(|((_, name), _)| name.clone()).collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn pin(&self, key: &PinKey) -> Option<usize> {
        self.pins.get(key).map(|&node| self.root(node))
    }

    /// The nets of the schematic as it was are the first nodes.
    pub fn net(&self, net: Net) -> usize {
        self.root(net.0 as usize)
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parents[a.max(b)] = a.min(b);
    }

    pub fn join_pins(&mut self, a: &PinKey, b: &PinKey) {
        if let (Some(a), Some(b)) = (self.pin(a), self.pin(b)) {
            self.join(a, b);
        }
    }

    pub fn root(&self, mut node: usize) -> usize {
        while self.parents[node] != node {
            node = self.parents[node];
        }
        node
    }

    /// Refuses a schematic whose pins aren't joined in just this way, and names the first that isn't. `new` says which
    /// part a symbol is, by its uuid.
    pub fn check(&self, schematic: &Schematic, nets: &Nets, new: &HashMap<Arc<str>, Who>) -> Result<(), Error> {
        let (mut there, mut back) = (HashMap::new(), HashMap::new());
        let (mut wrong, mut count) = (None, 0);
        each_pin(schematic, |mut key, item| {
            if let Who::Old(uuid) = &key.who
                && let Some(who) = new.get(uuid)
            {
                key.who = who.clone();
            }
            count += 1;
            let net = nets.net(key.instance as usize, item);
            let fits = self.pin(&key).zip(net).is_some_and(|(wanted, net)| {
                *there.entry(wanted).or_insert(net) == net && *back.entry(net).or_insert(wanted) == wanted
            });
            if !fits && wrong.is_none() {
                wrong = Some((key.instance, item, net));
            }
        });
        if wrong.is_none() && count == self.pins.len() {
            return Ok(());
        }
        let named = wrong.and_then(|(instance, item, net)| {
            let net = net.map_or(String::new(), |net| {
                format!(", on {}", ecad_nets::net_short(nets.name(net)))
            });
            Some(format!(
                " The first pin that came out wrong is {}{net}. Try the others without it.",
                pin_name(schematic, instance, item)?
            ))
        });
        unfit(format!(
            "Couldn't draw these connections without changing others.{}",
            named.unwrap_or_default()
        ))
    }
}

/// What people call a pin, such as U1.4.
fn pin_name(schematic: &Schematic, instance: u32, item: Item) -> Option<String> {
    let Item::Pin(symbol, pin) = item else { return None };
    let page = Page::new(schematic, instance as usize)?;
    let symbol = page.sheet().symbols.get(symbol as usize)?;
    let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(pin as usize)?;
    Some(format!("{}.{}", page.reference(symbol), pin.number))
}

/// Goes over the pins of all parts on every use of every sheet. The pins that name supplies are not among them.
pub(super) fn each_pin(schematic: &Schematic, mut take: impl FnMut(PinKey, Item)) {
    for instance in 0..schematic.instances.len() {
        let Some(page) = Page::new(schematic, instance) else {
            continue;
        };
        let sheet = page.sheet();
        for (n, symbol) in sheet.symbols.iter().enumerate() {
            let is_power = symbol.def.and_then(|d| sheet.library.get(d)).is_some_and(|d| d.power);
            for (k, pin) in pins(sheet, symbol, page.unit(symbol)).enumerate() {
                if is_power && pin.kind == PinKind::PowerIn {
                    continue;
                }
                let key = PinKey {
                    instance: instance as u32,
                    who: Who::Old(symbol.uuid.clone()),
                    pin: k as u32,
                };
                take(key, Item::Pin(n as u32, k as u32));
            }
        }
    }
}

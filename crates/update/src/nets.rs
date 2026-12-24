//! The nets that pads are to join, by name and by number.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_check::parity::{Difference, PartPin};
use ecad_model::{Board, NetClass, NetId, PinKind};

/// The nets of the board, and those it still lacks.
pub(crate) struct NetNumbers<'a> {
    known: HashMap<Arc<str>, NetId>,
    /// With their classes, in the order of their numbers.
    pub new: Vec<(Arc<str>, NetClass)>,
    class_of: &'a mut dyn FnMut(&str) -> NetClass,
}

impl<'a> NetNumbers<'a> {
    pub fn of(board: &Board, class_of: &'a mut dyn FnMut(&str) -> NetClass) -> Self {
        let mut known = HashMap::from([(Arc::default(), NetId::NONE)]);
        for (number, net) in (0..).map(NetId).zip(&*board.nets) {
            known.entry(net.name.clone()).or_insert(number);
        }
        // A board without any gets the one that stands for none first.
        Self {
            known,
            new: vec![],
            class_of,
        }
    }

    /// The number of a net, which is noted as new if the board lacks it.
    pub fn number(&mut self, name: &str, board: &Board) -> NetId {
        if let Some(&known) = self.known.get(name) {
            return known;
        }
        let name: Arc<str> = name.into();
        let number = NetId((board.nets.len().max(1) + self.new.len()) as u32);
        self.new.push((name.clone(), (self.class_of)(&name)));
        self.known.insert(name, number);
        number
    }

    /// The net for one of the pads of a pin. Pads of a pin that joins nothing are not to be joined to each other
    /// either, so each gets a net of its own. `taken` are the names that pads of the part have.
    pub fn name_for(&self, pin: &PartPin, taken: &mut HashSet<Arc<str>>) -> Arc<str> {
        let is_free = |name: &Arc<str>| !taken.contains(name);
        let mut name = pin.net.clone();
        // A pin that is not to be connected may still be tied to a net. KiCad gives such a pad a net of its own as well.
        let is_tied = pin.kind == PinKind::NoConnect && !is_loose(&name);
        if pin.no_connect && !is_tied && !name.is_empty() {
            // The schematic may have a net that is really called that.
            let is_ours = |name: &Arc<str>| is_loose(name) || !self.known.contains_key(name);
            let mut others = (1..).map(|n| Arc::<str>::from(format!("{}_{n}", pin.net)));
            if !is_free(&name) {
                name = others.find(|n| is_free(n) && is_ours(n)).unwrap_or(name);
            }
        }
        taken.insert(name.clone());
        name
    }
}

/// Whether a net joins nothing and only has a name because KiCad gives every pin one.
pub(crate) fn is_loose(net: &str) -> bool {
    net.is_empty() || net.starts_with("unconnected-")
}

/// The name of the net that a pad of the footprint in question is on.
pub(crate) fn net_of<'b>(difference: &Difference, pad: usize, board: &'b Board) -> &'b str {
    let part = difference.footprint.and_then(|f| board.footprints.get(f));
    let net = part.and_then(|f| board.nets.get(f.pads.get(pad)?.net.0 as usize));
    net.map_or("", |n| &n.name)
}

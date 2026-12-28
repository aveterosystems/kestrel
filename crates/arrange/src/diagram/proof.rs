//! The proof that the diagram joins what was joined before: every pin of every sheet has the same company, but for the
//! signals that it was to bring together. Parts that go to another sheet are known by their references there.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ecad_model::Schematic;
use ecad_nets::{Item, Net, Nets, Page, pins, unescape};

use super::signals::{Signals, goes_beyond};
use crate::Error;
use crate::drawing::unfit;

/// An error if other pins are joined than before.
pub(super) fn compare(before: &Schematic, after: &Schematic, signals: &Signals) -> Result<(), Error> {
    let (old, new) = (Nets::build(before), Nets::build(after));
    let together = brought_together(before, &old, signals);
    let mut now_of: BTreeMap<Net, Net> = BTreeMap::new();
    let mut was_of: BTreeMap<Net, Net> = BTreeMap::new();
    for net in old.all() {
        for &(instance, item) in old.items(net) {
            if !matches!(item, Item::Pin(..)) || instance == 0 {
                continue;
            }
            let was = together.get(&net).copied().unwrap_or(net);
            let now = new
                .net(instance as usize, item)
                .filter(|&now| *now_of.entry(was).or_insert(now) == now && *was_of.entry(now).or_insert(was) == was);
            if now.is_none() {
                return unfit(format!(
                    "The block diagram would join other pins on the net {}. Nothing was drawn.",
                    unescape(old.name(net))
                ));
            }
        }
    }
    Ok(())
}

/// A pin by the reference and the unit of its part, and its place there.
type PinName = (String, u32, usize);

/// The pins of each net by their parts.
pub(super) fn joined(schematic: &Schematic) -> BTreeSet<BTreeSet<PinName>> {
    let mut sets: BTreeMap<Net, BTreeSet<PinName>> = BTreeMap::new();
    each_pin(schematic, &Nets::build(schematic), |pin, net| {
        sets.entry(net).or_default().insert(pin);
    });
    sets.into_values().collect()
}

/// The nets that have another whole name now: what it was, and what it is.
pub(super) fn renamed(before: &Schematic, after: &Schematic) -> Vec<(Arc<str>, Arc<str>)> {
    let (old, new) = (Nets::build(before), Nets::build(after));
    let mut names: BTreeMap<PinName, String> = BTreeMap::new();
    each_pin(before, &old, |pin, net| {
        names.insert(pin, old.name(net).to_owned());
    });
    let mut renamed = BTreeSet::new();
    each_pin(after, &new, |pin, net| {
        let now = new.name(net);
        if let Some(was) = names.get(&pin).filter(|was| *was != now && !was.is_empty()) {
            renamed.insert((Arc::from(was.as_str()), Arc::from(now)));
        }
    });
    renamed.into_iter().collect()
}

/// Goes through the pins of all parts, without the signs of supplies.
fn each_pin(schematic: &Schematic, nets: &Nets, mut told: impl FnMut(PinName, Net)) {
    for page in (0..schematic.instances.len()).filter_map(|n| Page::new(schematic, n)) {
        for (n, symbol) in page.sheet().symbols.iter().enumerate() {
            let (reference, unit) = (page.reference(symbol), page.unit(symbol));
            if reference.starts_with('#') {
                continue;
            }
            for pin in 0..pins(page.sheet(), symbol, unit).count() {
                if let Some(net) = nets.net(page.instance, Item::Pin(n as u32, pin as u32)) {
                    told((reference.to_owned(), unit, pin), net);
                }
            }
        }
    }
}

/// Nets that are to be one now, each with the first of them.
fn brought_together(before: &Schematic, nets: &Nets, signals: &Signals) -> BTreeMap<Net, Net> {
    let mut together = BTreeMap::new();
    for signal in signals.all.iter().filter(|signal| signal.was_apart) {
        let mut first = None;
        for end in &signal.ends {
            let one = &signals.boxes[end.on];
            let labels = before.sheets[one.sheet].labels.iter().enumerate();
            let of = labels.filter(|(_, label)| goes_beyond(label) && unescape(&label.text) == *end.name);
            for net in of.filter_map(|(n, _)| nets.net(one.instance, Item::Label(n as u32))) {
                together.insert(net, *first.get_or_insert(net));
            }
        }
    }
    together
}

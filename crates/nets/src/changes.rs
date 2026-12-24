//! What became of the nets when a schematic was edited.

use std::collections::{BTreeMap, HashMap};

use ecad_model::Schematic;

use crate::graph::sets::{apart, root_of};
use crate::{Item, Net, Nets};

/// Nets that share pins, and are not what they were. Two before and one after were joined, one before and two
/// after were split, and one of each has another name or other pins. A side with none is a net that came or went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetChange {
    /// Of the nets before.
    pub before: Vec<Net>,
    /// Of the nets after.
    pub after: Vec<Net>,
}

/// A pin, wherever it is in the lists of its sheet: the use of the sheet before, the symbol and the pin.
type Pin<'a> = (u32, &'a str, u32);

/// The nets that differ between two states of one schematic. Nets without a pin do not count.
pub fn net_changes(before: (&Schematic, &Nets), after: (&Schematic, &Nets)) -> Vec<NetChange> {
    let first_after = before.1.all().count();
    let mut sets = apart(first_after + after.1.all().count());
    let mut differs = vec![false; sets.len()];
    let mut has_pins = vec![false; sets.len()];

    let uses: HashMap<&str, u32> = before.0.instances.iter().map(|i| &*i.path).zip(0..).collect();
    let same = |use_of: usize| uses.get(&*after.0.instances[use_of].path).copied();
    let mut were: HashMap<Pin, usize> = pins(before.0, before.1, |n| Some(n as u32))
        .filter_map(|(p, n)| Some((p?, n)))
        .collect();
    were.values().for_each(|&net| has_pins[net] = true);
    for (pin, net) in pins(after.0, after.1, same) {
        let net = first_after + net;
        has_pins[net] = true;
        match pin.and_then(|pin| were.remove(&pin)) {
            Some(was) => {
                let (a, b) = (root_of(&mut sets, was), root_of(&mut sets, net));
                sets[b] = a;
            }
            None => differs[net] = true,
        }
    }
    were.values().for_each(|&net| differs[net] = true);

    let mut changes: BTreeMap<usize, (NetChange, bool)> = BTreeMap::new();
    for n in (0..sets.len()).filter(|&n| has_pins[n]) {
        let (change, is_other) = changes.entry(root_of(&mut sets, n)).or_default();
        *is_other |= differs[n];
        match n.checked_sub(first_after) {
            None => change.before.push(Net(n as u32)),
            Some(n) => change.after.push(Net(n as u32)),
        }
    }
    let is_other = |change: &NetChange| match (&change.before[..], &change.after[..]) {
        ([a], [b]) => before.1.name(*a) != after.1.name(*b),
        _ => true,
    };
    let changes = changes
        .into_values()
        .filter(|(change, differs)| *differs || is_other(change));
    changes.map(|(change, _)| change).collect()
}

/// Every pin with the number of its net. A pin has no name when `same` knows no use of its sheet before.
fn pins<'a>(
    s: &'a Schematic,
    nets: &'a Nets,
    same: impl Fn(usize) -> Option<u32>,
) -> impl Iterator<Item = (Option<Pin<'a>>, usize)> {
    let items = nets.all().flat_map(|net| nets.items(net).iter().map(move |i| (net, i)));
    items.filter_map(move |(net, &(use_of, item))| {
        let Item::Pin(symbol, pin) = item else { return None };
        let sheet = &s.sheets[s.instances[use_of as usize].sheet];
        let uuid = &*sheet.symbols[symbol as usize].uuid;
        Some((same(use_of as usize).map(|use_of| (use_of, uuid, pin)), net.0 as usize))
    })
}

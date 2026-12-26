//! Units and pins whose nets were swapped on the board.
//!
//! Ported from KiCad: eeschema/tools/backannotate.cpp, `PlanBackannotateUnitSwaps` and `applyPinSwaps`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{HashMap, HashSet};

use ecad_check::erc::Spot;
use ecad_check::parity::{Change, Difference, can_join};
use ecad_edit::schematic::{Command, Setting, SheetItem};
use ecad_model::{Board, Schematic, Symbol, SymbolDef};
use ecad_nets::Item;

use super::sentences;
use crate::Proposal;
use crate::nets::is_loose;

/// One unit of a part as it is drawn, with the numbers of its pins in the order of its drawing.
struct Unit {
    spot: Spot,
    unit: u32,
    pins: Vec<String>,
}

/// The changes that the net differences of one footprint, `at`, ask for: swapped units, swapped pins, and nets that
/// are only different.
pub(super) fn swaps(differences: Vec<Difference>, schematic: &Schematic, board: &Board, at: usize) -> Vec<Proposal> {
    let Some((part, footprint)) = differences[0].part.clone().zip(board.footprints.get(at)) else {
        return vec![];
    };
    let mut pads: HashMap<&str, &str> = HashMap::new();
    for pad in footprint.pads.iter().filter(|p| can_join(p, board)) {
        let net = board.nets.get(pad.net.0 as usize).map_or("", |n| &n.name);
        pads.entry(&pad.number).or_insert(net);
    }
    let pins: HashMap<&str, &str> = part.pins.iter().map(|p| (&*p.number, &*p.net)).collect();
    let units: Vec<Unit> = part.symbols.iter().filter_map(|&s| unit(schematic, s)).collect();
    let mut out = vec![];
    let mut done: HashSet<String> = HashSet::new();
    for (first, second) in unit_swaps(&units, &pads, &pins) {
        let (a, b) = (&units[first], &units[second]);
        done.extend(a.pins.iter().chain(&b.pins).cloned());
        let difference = Difference {
            symbols: vec![a.spot, b.spot],
            ..differences[0].clone()
        };
        out.push(sentences::units(difference, (a.unit, b.unit)));
    }
    let number = |d: &Difference| match d.change {
        Change::MoveToNet { pad, .. } => footprint.pads.get(pad).map(|p| p.number.to_string()),
        _ => None,
    };
    let left: Vec<(String, Difference)> = differences
        .into_iter()
        .filter_map(|d| Some((number(&d)?, d)))
        .filter(|(n, _)| !done.contains(n))
        .collect();
    let pairs = pin_swaps(&left, &pads, &pins);
    for &(a, b) in &pairs {
        out.push(sentences::pins(left[a].1.clone(), [&left[a].0, &left[b].0]));
    }
    let paired: HashSet<usize> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
    let others = left.into_iter().enumerate().filter(|(n, _)| !paired.contains(n));
    out.extend(others.map(|(_, (_, d))| sentences::net(d, board)));
    out
}

/// The commands that give two symbols each other's units, on the uses in question.
pub(super) fn swap_units(schematic: &Schematic, items: &[(SheetItem, usize)]) -> Vec<Command> {
    let [(a, on_a), (b, on_b)] = items else {
        return vec![];
    };
    let unit_of = |item: &SheetItem, on: usize| {
        let Item::Symbol(n) = item.item else { return None };
        unit(schematic, (on as u32, Item::Symbol(n))).map(|u| u.unit)
    };
    let (Some(unit_a), Some(unit_b)) = (unit_of(a, *on_a), unit_of(b, *on_b)) else {
        return vec![];
    };
    let set = |item: SheetItem, to: u32, on: usize| Command::Set {
        items: vec![item],
        to: Setting::Unit { to, on: Some(on) },
    };
    vec![set(*a, unit_b, *on_a), set(*b, unit_a, *on_b)]
}

/// A symbol as one unit, on the use of its sheet that the spot names.
fn unit(schematic: &Schematic, spot: Spot) -> Option<Unit> {
    let Item::Symbol(n) = spot.1 else { return None };
    let instance = schematic.instances.get(spot.0 as usize)?;
    let sheet = schematic.sheets.get(instance.sheet)?;
    let symbol = sheet.symbols.get(n as usize)?;
    let def = sheet.library.get(symbol.def?)?;
    let own = symbol.instances.iter().find(|i| i.path == instance.path);
    let unit = own.map_or(symbol.unit, |i| i.unit);
    Some(Unit {
        spot,
        unit,
        pins: pins_of(def, symbol, unit),
    })
}

/// The numbers of the pins that only this unit has, in the order of the drawing.
fn pins_of(def: &SymbolDef, symbol: &Symbol, unit: u32) -> Vec<String> {
    let own = def
        .units
        .iter()
        .filter(|u| u.unit == unit && (u.body == 0 || u.body == symbol.body));
    own.flat_map(|u| u.pins.iter().map(|p| p.number.to_string())).collect()
}

/// Which units to swap, as pairs of places in `units`, so that each unit is where the board has its nets. Nothing
/// when no such order is found, or when they are in it already.
fn unit_swaps(units: &[Unit], pads: &HashMap<&str, &str>, pins: &HashMap<&str, &str>) -> Vec<(usize, usize)> {
    let nets = |unit: &Unit, of: &HashMap<&str, &str>| -> Vec<String> {
        let net = |pin: &String| of.get(pin.as_str()).copied().unwrap_or("").to_owned();
        unit.pins.iter().map(net).collect()
    };
    let mut target: Vec<usize> = vec![];
    let mut used: HashSet<usize> = HashSet::new();
    for unit in units {
        let wanted = nets(unit, pads);
        let free = (0..units.len()).find(|&n| !used.contains(&n) && nets(&units[n], pins) == wanted);
        let Some(found) = free else { return vec![] };
        used.insert(found);
        target.push(found);
    }
    cycles_as_swaps(&target)
}

/// Each cycle of `target` as swaps of neighbours, last first, as KiCad makes them.
fn cycles_as_swaps(target: &[usize]) -> Vec<(usize, usize)> {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut swaps = vec![];
    for start in 0..target.len() {
        let mut cycle = vec![];
        let mut at = start;
        while seen.insert(at) {
            cycle.push(at);
            if target[at] == at {
                break;
            }
            at = target[at];
        }
        for i in (1..cycle.len()).rev() {
            swaps.push((cycle[i - 1], cycle[i]));
        }
    }
    swaps
}

/// Pairs of pins, as places in `left`, whose nets the board has the other way round.
fn pin_swaps(
    left: &[(String, Difference)],
    pads: &HashMap<&str, &str>,
    pins: &HashMap<&str, &str>,
) -> Vec<(usize, usize)> {
    let nets = |n: &str| (pins.get(n).copied().unwrap_or(""), pads.get(n).copied().unwrap_or(""));
    let mut taken: HashSet<usize> = HashSet::new();
    let mut pairs = vec![];
    for (a, (first, _)) in left.iter().enumerate() {
        let (now, wanted) = nets(first);
        if taken.contains(&a) || is_loose(now) || is_loose(wanted) {
            continue;
        }
        let partner = (a + 1..left.len()).find(|&b| !taken.contains(&b) && nets(&left[b].0) == (wanted, now));
        if let Some(b) = partner {
            taken.extend([a, b]);
            pairs.push((a, b));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::cycles_as_swaps;

    #[test]
    fn a_cycle_of_three_is_two_swaps_and_order_is_none() {
        assert_eq!(cycles_as_swaps(&[0, 1, 2]), []);
        assert_eq!(cycles_as_swaps(&[1, 0]), [(0, 1)]);
        // 0 wants to be 1, 1 wants 2, 2 wants 0.
        assert_eq!(cycles_as_swaps(&[1, 2, 0]), [(1, 2), (0, 1)]);
    }
}

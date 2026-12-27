//! Every pin of the symbol has a pad on the footprint, and every pad a pin.

use std::collections::HashSet;

use ecad_model::{Footprint, PadKind, PinKind, Point, SymbolDef};

use super::{Check, Weight};

/// The numbers of the pads that have a pin to join. Those that only hold the part or shield it are left out.
pub(super) fn numbers(footprint: &Footprint) -> Vec<&str> {
    let mut seen = HashSet::new();
    let pads = footprint.pads.iter().filter(|pad| pad.kind != PadKind::Unplated);
    let numbers = pads.map(|pad| &*pad.number);
    numbers
        .filter(|number| !number.is_empty() && !holds(number) && seen.insert(*number))
        .collect()
}

/// `MP` and `SH` are what KiCad's libraries call mounting pads and shields, and `S1` and so on are shields too.
fn holds(number: &str) -> bool {
    let shield = number
        .strip_prefix('S')
        .is_some_and(|rest| rest.bytes().all(|c| c.is_ascii_digit()));
    shield || matches!(number, "MP" | "SH")
}

/// A pin of the symbol by one of its numbers.
struct Pin {
    number: String,
    kind: PinKind,
    /// Its unit and its place in that. Pins in one place are joined.
    at: (u32, Point),
}

fn pins(symbol: &SymbolDef) -> Vec<Pin> {
    let mut seen = HashSet::new();
    let mut pins = Vec::new();
    for (unit, pin) in symbol
        .units
        .iter()
        .flat_map(|unit| unit.pins.iter().map(|pin| (unit.unit, pin)))
    {
        for number in ecad_nets::stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]) {
            if !number.is_empty() && seen.insert(number.clone()) {
                pins.push(Pin {
                    number,
                    kind: pin.kind,
                    at: (unit, pin.at),
                });
            }
        }
    }
    pins
}

/// The numbers of the pads that the symbol has no pin for. Those that only hold the part are left out.
pub fn without_pin<'a>(symbol: &SymbolDef, footprint: &'a Footprint) -> Vec<&'a str> {
    let pins = pins(symbol);
    let seen: HashSet<_> = pins.iter().map(|pin| &*pin.number).collect();
    let numbers = numbers(footprint).into_iter();
    numbers.filter(|number| !seen.contains(number)).collect()
}

pub(super) fn check(symbol: &SymbolDef, footprint: &Footprint) -> Vec<Check> {
    let pins = pins(symbol);
    let pads: HashSet<_> = footprint.pads.iter().map(|pad| &*pad.number).collect();
    let has_pad = |pin: &&Pin| pads.contains(&*pin.number);
    let reached: HashSet<_> = pins.iter().filter(has_pad).map(|pin| pin.at).collect();
    let (mut lost, mut joined) = (Vec::new(), Vec::new());
    for pin in pins.iter().filter(|pin| !has_pad(pin)) {
        if reached.contains(&pin.at) {
            joined.push(&*pin.number);
        } else if !matches!(pin.kind, PinKind::NoConnect | PinKind::Free) {
            // One that joins nothing needs no pad.
            lost.push(&*pin.number);
        }
    }
    let mut checks = Vec::new();
    if !lost.is_empty() {
        let text = match lost.len() {
            1 => format!("Pin {} has no pad on this footprint.", lost[0]),
            _ => format!("Pins {} have no pad on this footprint.", few(&lost)),
        };
        checks.push(Check::new(Weight::Bad, text));
    }
    if !joined.is_empty() {
        let text = match joined.len() {
            1 => format!("Pin {} has no pad, but is connected to a pin that does.", joined[0]),
            _ => format!("Pins {} have no pad, but are connected to pins that do.", few(&joined)),
        };
        checks.push(Check::new(Weight::Note, text));
    }
    if checks.is_empty() && !pins.is_empty() {
        let text = match pins.len() {
            _ if !pins.iter().all(|pin| has_pad(&pin)) => "Every connected pin has a pad.".to_owned(),
            1 => "The pin has a pad.".to_owned(),
            2 => "Both pins have a pad.".to_owned(),
            n => format!("All {n} pins have a pad."),
        };
        checks.push(Check::new(Weight::Good, text));
    }
    let alone = without_pin(symbol, footprint);
    if !alone.is_empty() {
        let text = match alone.len() {
            1 => format!("Pad {} has no pin on the symbol and won't be connected.", alone[0]),
            _ => format!("Pads {} have no pin on the symbol and won't be connected.", few(&alone)),
        };
        checks.push(Check::new(Weight::Note, text));
    }
    checks
}

/// The first few numbers, and how many more there are.
fn few(numbers: &[&str]) -> String {
    const SHOWN: usize = 6;
    match numbers.len().saturating_sub(SHOWN) {
        0 | 1 => numbers.join(", "),
        more => format!("{} and {more} more", numbers[..SHOWN].join(", ")),
    }
}

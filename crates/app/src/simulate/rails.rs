//! Which nets carry supply, how many volts each has, and which parts feed and load it.

use std::collections::{HashMap, HashSet};

use ecad_model::{NetId, PinKind};
use ecad_nets::{Page, pins, stacked};

use crate::design::{Design, names::net_short};

/// A net that carries power, as far as the design itself says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rail {
    pub net: NetId,
    /// As its name says, such as 3.3 for +3V3.
    pub volts: Option<f64>,
    /// The part that most likely feeds it.
    pub source: Option<usize>,
    /// Parts that take power from it.
    pub loads: Vec<usize>,
}

pub(crate) fn is_ground(net: &str) -> bool {
    let n = net_short(net).to_uppercase();
    n.contains("GND") || n.starts_with("VSS") || n == "0V" || n == "EARTH"
}

/// The voltage in a net's name: 3V3, 3.3V and VBUS all say one.
fn volts(net: &str) -> Option<f64> {
    let n = net_short(net).to_uppercase();
    let figure = |c: char| c.is_ascii_digit() || c == '.';
    for (i, _) in n.match_indices('V') {
        let (before, after) = (&n[..i], &n[i + 1..]);
        let whole = &before[before.trim_end_matches(figure).len()..];
        let part = &after[..after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len()];
        let text = if whole.contains('.') || part.is_empty() {
            whole.to_owned()
        } else {
            format!("{whole}.{part}")
        };
        if let Some(v) = text
            .parse::<f64>()
            .ok()
            .filter(|v| !whole.is_empty() && (0.1..=100.).contains(v))
        {
            let below = before.strip_suffix(whole).is_some_and(|b| b == "-");
            return Some(if below { -v } else { v });
        }
    }
    n.contains("VBUS").then_some(5.)
}

/// What each pin of each part is for, by the part and the pad's number.
fn kinds(design: &Design) -> HashMap<(usize, String), PinKind> {
    let mut out = HashMap::new();
    for (name, uses) in &design.facts.symbols {
        let Some(&part) = design.facts.part_of.get(name) else {
            continue;
        };
        for &(at, symbol) in uses {
            let Some(page) = Page::new(&design.schematic, at) else {
                continue;
            };
            let Some(y) = page.sheet().symbols.get(symbol as usize) else {
                continue;
            };
            for pin in pins(page.sheet(), y, page.unit(y)) {
                let numbers = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
                out.extend(numbers.into_iter().map(|n| ((part, n), pin.kind)));
            }
        }
    }
    out
}

/// What cables are plugged or screwed into.
const CONNECTORS: &[&str] = &["J", "P", "CN", "X", "BT", "B", "USB", "CON"];

/// The most likely feeds of a net that no power output is on: a coil, then a connector or battery, then whatever
/// passes current on from another net.
const FEEDS: [&[&str]; 3] = [&["L"], CONNECTORS, PASSERS];

const CHIPS: &[&str] = &["U", "IC"];

/// Parts that pass current on from one net to another.
const PASSERS: &[&str] = &["FB", "F", "D", "Q", "JP", "SJ"];

fn letters(design: &Design, part: usize) -> &str {
    let name = design.board.footprints.get(part).map_or("", |f| f.reference());
    name.trim_end_matches(|c: char| !c.is_ascii_alphabetic())
}

/// Whether a part is a connector, by its name.
pub(super) fn is_connector(design: &Design, part: usize) -> bool {
    CONNECTORS.contains(&letters(design, part))
}

/// The nets a part is on, without the grounds.
fn nets_of(design: &Design, part: usize) -> impl Iterator<Item = NetId> + '_ {
    let pads = design.board.footprints.get(part).into_iter().flat_map(|f| &f.pads);
    pads.map(|p| p.net).filter(|n| {
        let net = design.board.nets.get(n.0 as usize);
        *n != NetId::NONE && net.is_some_and(|net| !is_ground(&net.name))
    })
}

/// The part whose ground the current of a source goes back to. A coil or a jumper has none of its own, and there it
/// is the regulator behind it.
pub(super) fn regulator(design: &Design, source: usize, net: NetId) -> Option<usize> {
    let grounded = |p: usize| {
        let pads = &design.board.footprints[p].pads;
        pads.iter().any(|p| {
            design
                .board
                .nets
                .get(p.net.0 as usize)
                .is_some_and(|n| is_ground(&n.name))
        })
    };
    let mut seen = HashSet::from([source]);
    let mut now = vec![source];
    // A jumper, a coil and the regulator are three steps.
    for _ in 0..4 {
        if let Some(&p) = now.iter().find(|&&p| grounded(p)) {
            return Some(p);
        }
        let nets: Vec<NetId> = now
            .iter()
            .flat_map(|&p| nets_of(design, p))
            .filter(|n| *n != net)
            .collect();
        let parts = nets.iter().flat_map(|&n| &design.net(n).pins).map(|p| p.0);
        // These lead to ground, but the current does not come from them.
        now = parts
            .filter(|&p| !["C", "R", "TP"].contains(&letters(design, p)) && seen.insert(p))
            .collect();
    }
    None
}

pub(crate) fn rails(design: &Design) -> Vec<Rail> {
    let kinds = kinds(design);
    let parts = &design.board.footprints;
    let letters = |p: usize| letters(design, p);
    let one = |&net: &NetId| {
        let name = &design.board.nets.get(net.0 as usize)?.name;
        if is_ground(name) {
            return None;
        }
        let on = &design.net(net).pins;
        let with = |kind: PinKind| -> Vec<usize> {
            let is = |&&(p, k): &&(usize, usize)| {
                let number = parts[p].pads[k].number.to_string();
                kinds.get(&(p, number)) == Some(&kind)
            };
            let mut l: Vec<usize> = on.iter().filter(is).map(|p| p.0).collect();
            l.sort_unstable();
            l.dedup();
            l
        };
        let (takes, gives) = (with(PinKind::PowerIn), with(PinKind::PowerOut));
        let volts = volts(name);
        // One part with nothing but its capacitors is a supply made inside that part.
        let shared = on.iter().any(|p| !takes.contains(&p.0) && letters(p.0) != "C") || takes.len() > 1;
        if volts.is_none() && gives.is_empty() && (takes.is_empty() || !shared) {
            return None;
        }
        let feed = |list: &&[&str]| on.iter().map(|p| p.0).find(|&p| list.contains(&letters(p)));
        // A jumper or a bead right behind a coil is where the net begins.
        let behind = |&p: &usize| {
            let others = nets_of(design, p).filter(|n| *n != net);
            let mut near = others.flat_map(|n| &design.net(n).pins);
            PASSERS.contains(&letters(p)) && near.any(|q| letters(q.0) == "L")
        };
        let coil = || feed(&FEEDS[0]).or_else(|| on.iter().map(|p| p.0).find(behind));
        // A switching regulator only senses its output, and the current comes through its coil.
        let switches = |g: usize| {
            let own: HashSet<NetId> = nets_of(design, g).filter(|n| *n != net).collect();
            feed(&FEEDS[0]).filter(|&l| nets_of(design, l).any(|n| own.contains(&n)))
        };
        let gives = gives.first().map(|&g| switches(g).unwrap_or(g));
        let source = gives.or_else(coil);
        let source = source.or_else(|| FEEDS.iter().find_map(feed));
        let mut loads: Vec<usize> = takes.into_iter().filter(|p| Some(*p) != source).collect();
        if loads.is_empty() {
            // The pins do not say, so it is most likely the chips.
            let chips = on.iter().map(|p| p.0);
            loads.extend(chips.filter(|p| Some(*p) != source && CHIPS.contains(&letters(*p))));
            loads.sort_unstable();
            loads.dedup();
        }
        Some(Rail {
            net,
            volts,
            source,
            loads,
        })
    };
    let mut out: Vec<Rail> = design.facts.net_list.iter().filter_map(one).collect();
    // The ones that feed the most come first, and otherwise they stay in name order.
    out.sort_by_key(|r| std::cmp::Reverse(r.loads.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_their_voltage() {
        for (name, wanted) in [
            ("+3V3", Some(3.3)),
            ("/Power/+5V", Some(5.)),
            ("VDD_3.3V", Some(3.3)),
            ("P1V05", Some(1.05)),
            ("-12V", Some(-12.)),
            ("+12V0", Some(12.)),
            ("/Debugger/USB.VBUS", Some(5.)),
            ("VDD", None),
            ("LEVEL1", None),
            ("V1", None),
        ] {
            assert_eq!(volts(name), wanted, "{name}");
        }
        for (name, wanted) in [("GND", true), ("/x/AGND", true), ("VSSA", true), ("+3V3", false)] {
            assert_eq!(is_ground(name), wanted, "{name}");
        }
    }
}

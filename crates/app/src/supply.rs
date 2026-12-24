//! Which nets carry power, what feeds each and what draws from it. The design suggests, and the simulation setup
//! holds what the user said.

use std::collections::{HashMap, HashSet};

use ecad_model::{NetId, PadKind, PinKind};
use ecad_nets::{Page, pins, stacked};
use ecad_sim::{Demand, Load, PartHeat, Pins, Setup, Supply};

use crate::design::{Design, net_short};

/// A net that carries power, as far as the design itself says.
#[derive(Clone, Debug, PartialEq)]
pub struct Rail {
    pub net: NetId,
    /// As its name says, such as 3.3 for +3V3.
    pub volts: Option<f64>,
    /// The part that most likely feeds it.
    pub source: Option<usize>,
    /// Parts that take power from it.
    pub loads: Vec<usize>,
}

pub fn is_ground(net: &str) -> bool {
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
fn kinds(d: &Design) -> HashMap<(usize, String), PinKind> {
    let mut out = HashMap::new();
    for (name, uses) in &d.facts.symbols {
        let Some(&part) = d.facts.part_of.get(name) else {
            continue;
        };
        for &(at, symbol) in uses {
            let Some(page) = Page::new(&d.schematic, at) else {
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

/// The most likely feeds of a net that no power output is on: a coil, then a connector or battery, then whatever
/// passes current on from another net.
const FEEDS: [&[&str]; 3] = [&["L"], &["J", "P", "CN", "X", "BT", "B", "USB", "CON"], PASSERS];
/// Parts that pass current on from one net to another.
const PASSERS: &[&str] = &["FB", "F", "D", "Q", "JP", "SJ"];

fn letters(d: &Design, part: usize) -> &str {
    let name = d.board.footprints.get(part).map_or("", |f| f.reference());
    name.trim_end_matches(|c: char| !c.is_ascii_alphabetic())
}

/// The nets a part is on, without the grounds.
fn nets_of(d: &Design, part: usize) -> impl Iterator<Item = NetId> + '_ {
    let pads = d.board.footprints.get(part).into_iter().flat_map(|f| &f.pads);
    pads.map(|p| p.net).filter(|n| {
        let net = d.board.nets.get(n.0 as usize);
        *n != NetId::NONE && net.is_some_and(|net| !is_ground(&net.name))
    })
}

/// The part whose ground the current of a source goes back to. A coil or a jumper has none of its own, and there it
/// is the regulator behind it.
fn regulator(d: &Design, source: usize, net: NetId) -> Option<usize> {
    let grounded = |p: usize| {
        let pads = &d.board.footprints[p].pads;
        pads.iter()
            .any(|p| d.board.nets.get(p.net.0 as usize).is_some_and(|n| is_ground(&n.name)))
    };
    let mut seen = HashSet::from([source]);
    let mut now = vec![source];
    // A jumper, a coil and the regulator are three steps.
    for _ in 0..4 {
        if let Some(&p) = now.iter().find(|&&p| grounded(p)) {
            return Some(p);
        }
        let nets: Vec<NetId> = now.iter().flat_map(|&p| nets_of(d, p)).filter(|n| *n != net).collect();
        let parts = nets.iter().flat_map(|&n| &d.net(n).pins).map(|p| p.0);
        // These lead to ground, but the current does not come from them.
        now = parts
            .filter(|&p| !["C", "R", "TP"].contains(&letters(d, p)) && seen.insert(p))
            .collect();
    }
    None
}

pub fn rails(d: &Design) -> Vec<Rail> {
    let kinds = kinds(d);
    let parts = &d.board.footprints;
    let letters = |p: usize| letters(d, p);
    let one = |&net: &NetId| {
        let name = &d.board.nets.get(net.0 as usize)?.name;
        if is_ground(name) {
            return None;
        }
        let on = &d.net(net).pins;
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
            let others = nets_of(d, p).filter(|n| *n != net);
            let mut near = others.flat_map(|n| &d.net(n).pins);
            PASSERS.contains(&letters(p)) && near.any(|q| letters(q.0) == "L")
        };
        let coil = || feed(&FEEDS[0]).or_else(|| on.iter().map(|p| p.0).find(behind));
        // A switching regulator only senses its output, and the current comes through its coil.
        let switches = |g: usize| {
            let own: HashSet<NetId> = nets_of(d, g).filter(|n| *n != net).collect();
            feed(&FEEDS[0]).filter(|&l| nets_of(d, l).any(|n| own.contains(&n)))
        };
        let gives = gives.first().map(|&g| switches(g).unwrap_or(g));
        let source = gives.or_else(coil);
        let source = source.or_else(|| FEEDS.iter().find_map(feed));
        let loads = takes.into_iter().filter(|p| Some(*p) != source).collect();
        Some(Rail {
            net,
            volts,
            source,
            loads,
        })
    };
    let mut out: Vec<Rail> = d.facts.net_list.iter().filter_map(one).collect();
    // The ones that feed the most come first, and otherwise they stay in name order.
    out.sort_by_key(|r| std::cmp::Reverse(r.loads.len()));
    out
}

/// A current such as 0.5, 500m or 500 mA, or a power such as 2 W.
pub fn demand(text: &str) -> Option<Demand> {
    let text = text.trim();
    let (rest, watts) = match text.strip_suffix(['W', 'w']) {
        Some(r) => (r, true),
        None => (text.strip_suffix(['A', 'a']).unwrap_or(text), false),
    };
    let v = figure(rest).filter(|v| (0. ..=10_000.).contains(v))?;
    Some(if watts { Demand::Watts(v) } else { Demand::Amps(v) })
}

/// A number, with m or µ behind it if it is a small one.
pub fn figure(text: &str) -> Option<f64> {
    let text = text.trim();
    let (rest, by) = match text.strip_suffix('m') {
        Some(r) => (r, 1e3),
        None => match text.strip_suffix(['u', 'µ']) {
            Some(r) => (r, 1e6),
            None => (text, 1.),
        },
    };
    let v: f64 = rest.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v / by)
}

/// A demand as it is typed.
pub fn written(d: Demand) -> String {
    match d {
        Demand::Amps(v) => v.to_string(),
        Demand::Watts(v) => format!("{v} W"),
    }
}

/// The setup with what the design suggests filled in where the user has said nothing.
pub struct Supplies<'a> {
    pub design: &'a Design,
    pub setup: &'a mut Setup,
}

impl Supplies<'_> {
    fn name(&self, net: NetId) -> String {
        let n = self.design.board.nets.get(net.0 as usize);
        n.map_or(String::new(), |n| n.name.to_string())
    }

    fn reference(&self, part: usize) -> String {
        let f = self.design.board.footprints.get(part);
        f.map_or(String::new(), |f| f.reference().to_owned())
    }

    fn pins(&self, part: usize, net: NetId) -> Pins {
        Pins {
            part: self.reference(part),
            net: self.name(net),
            pads: vec![],
        }
    }

    /// Says what feeds a net, and at what voltage.
    pub fn feed(&mut self, net: NetId, part: usize, volts: f64) {
        let pins = self.pins(part, net);
        match self.setup.sources.iter_mut().find(|s| s.from.net == pins.net) {
            Some(s) => {
                s.volts = volts;
                if s.from.part != pins.part {
                    (s.from, s.to) = (pins, None);
                }
            }
            None => self.setup.sources.push(Supply {
                name: net_short(&pins.net),
                volts,
                from: pins,
                ..Default::default()
            }),
        }
        // A part cannot take back what it gives through the same pins.
        let s = self.pins(part, net);
        self.setup.loads.retain(|l| l.from != s);
        self.join(net);
    }

    /// Says what a part takes from a net. Without a figure it is left out.
    pub fn draw(&mut self, rail: &Rail, part: usize, draws: Option<Demand>) {
        let pins = self.pins(part, rail.net);
        let at = |l: &Load| l.from.net == pins.net && l.from.part == pins.part;
        let Some(draws) = draws else {
            self.setup.loads.retain(|l| !at(l));
            self.join(rail.net);
            return;
        };
        match self.setup.loads.iter_mut().find(|l| at(l)) {
            Some(l) => l.draws = draws,
            None => self.setup.loads.push(Load {
                name: pins.part.clone(),
                draws,
                from: pins.clone(),
                ..Default::default()
            }),
        }
        let fed = self.setup.sources.iter().any(|s| s.from.net == pins.net);
        if let (false, Some(source), Some(volts)) = (fed, rail.source, rail.volts) {
            self.feed(rail.net, source, volts);
        }
        self.join(rail.net);
    }

    pub fn warm(&mut self, part: usize, watts: Option<f64>) {
        let name = self.reference(part);
        let Some(watts) = watts else {
            self.setup.parts.retain(|p| p.part != name);
            return;
        };
        match self.setup.parts.iter_mut().find(|p| p.part == name) {
            Some(p) => p.watts = watts,
            None => self.setup.parts.push(PartHeat {
                part: name,
                watts,
                ..Default::default()
            }),
        }
    }

    /// The solver follows the current back only if every part on the net says where it leaves, so either all of them
    /// use one ground they share, or none does.
    fn join(&mut self, net: NetId) {
        let d = self.design;
        let name = self.name(net);
        let grounds = |part: &str| -> Vec<&str> {
            let part = d.facts.part_of.get(part).and_then(|&i| d.board.footprints.get(i));
            let pads = part.into_iter().flat_map(|f| &f.pads);
            let nets = pads.filter(|p| p.kind != PadKind::Unplated).filter_map(|p| {
                let n = d.board.nets.get(p.net.0 as usize)?;
                is_ground(&n.name).then_some(&*n.name)
            });
            nets.collect()
        };
        let s = &mut *self.setup;
        let mut ends: Vec<(String, &mut Option<Pins>)> = vec![];
        let sources = s.sources.iter_mut().filter(|s| s.from.net == name);
        ends.extend(sources.map(|s| {
            let part = d.facts.part_of.get(&*s.from.part);
            let part = part
                .and_then(|&p| regulator(d, p, net))
                .and_then(|p| d.board.footprints.get(p));
            let part = part.map_or(s.from.part.clone(), |f| f.reference().to_owned());
            (part, &mut s.to)
        }));
        let loads = s.loads.iter_mut().filter(|l| l.from.net == name);
        ends.extend(loads.map(|l| (l.from.part.clone(), &mut l.to)));
        let every: Vec<HashSet<&str>> = ends.iter().map(|e| grounds(&e.0).into_iter().collect()).collect();
        let mut shared: Vec<&str> = ends.first().map_or(vec![], |e| grounds(&e.0));
        shared.retain(|g| every.iter().all(|e| e.contains(g)));
        // The one the source has the most pins on.
        let count = |g: &str| shared.iter().filter(|s| **s == g).count();
        let ground = shared.iter().copied().max_by_key(|g| count(g));
        for (part, to) in ends {
            match ground {
                None => *to = None,
                Some(g) if to.as_ref().is_some_and(|t| t.net == g && t.part == part) => {}
                Some(g) => {
                    *to = Some(Pins {
                        part,
                        net: g.to_owned(),
                        pads: vec![],
                    });
                }
            }
        }
    }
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

    #[test]
    fn figures_are_read_as_engineers_type_them() {
        for (text, wanted) in [
            ("0.5", Some(Demand::Amps(0.5))),
            ("500m", Some(Demand::Amps(0.5))),
            (" 500 mA ", Some(Demand::Amps(0.5))),
            ("1,5", Some(Demand::Amps(1.5))),
            ("2 W", Some(Demand::Watts(2.))),
            ("20u", Some(Demand::Amps(2e-5))),
            ("-1", None),
            ("inf", None),
            ("x", None),
            ("", None),
        ] {
            assert_eq!(demand(text), wanted, "{text}");
        }
        assert_eq!(demand(&written(Demand::Watts(4.5))), Some(Demand::Watts(4.5)));
    }
}

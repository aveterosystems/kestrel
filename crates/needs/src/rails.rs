//! Which nets carry supply, how many volts each has, and which parts feed and load it.

use std::collections::HashSet;

use ecad_model::{NetId, PinKind};

use crate::circuit::Circuit;

/// A net that carries power, as far as the design itself says.
#[derive(Clone, Debug, PartialEq)]
pub struct Rail {
    pub net: NetId,
    /// As its name says, such as 3.3 for +3V3.
    pub volts: Option<f64>,
    /// The part that most likely feeds it, by its place in the board.
    pub source: Option<usize>,
    /// Parts that take power from it.
    pub loads: Vec<usize>,
}

/// What cables are plugged or screwed into.
const CONNECTORS: &[&str] = &["J", "P", "CN", "X", "BT", "B", "USB", "CON"];

/// The most likely feeds of a net that no power output is on: a coil, then a connector or battery, then whatever
/// passes current on from another net.
const FEEDS: [&[&str]; 3] = [&["L"], CONNECTORS, PASSERS];

const CHIPS: &[&str] = &["U", "IC"];

/// Parts that pass current on from one net to another.
const PASSERS: &[&str] = &["FB", "F", "D", "Q", "JP", "SJ"];

/// Whether a part is a connector, by its reference.
pub fn is_connector(reference: &str) -> bool {
    CONNECTORS.contains(&letters(reference))
}

fn letters(reference: &str) -> &str {
    reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic())
}

impl Circuit<'_> {
    /// The supplies among `nets`. The ones that feed the most come first, and otherwise they stay in the order given.
    pub fn rails(&self, nets: impl IntoIterator<Item = NetId>) -> Vec<Rail> {
        let mut out: Vec<Rail> = nets.into_iter().filter_map(|net| self.rail(net)).collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.loads.len()));
        out
    }

    /// The part whose ground the current of a source goes back to. A coil or a jumper has none of its own, and there it
    /// is the regulator behind it.
    pub fn regulator(&self, source: usize, net: NetId) -> Option<usize> {
        let grounded = |p: usize| {
            self.parts
                .get(p)
                .is_some_and(|p| p.pins.iter().any(|p| self.is_ground(p.net)))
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
                .flat_map(|&p| self.nets_of(p))
                .filter(|n| *n != net)
                .collect();
            let parts = nets.iter().flat_map(|&n| self.on(n)).map(|p| p.0);
            // These lead to ground, but the current does not come from them.
            now = parts
                .filter(|&p| !["C", "R", "TP"].contains(&self.letters(p)) && seen.insert(p))
                .collect();
        }
        None
    }

    /// The nets that supply something, out of `likely`, with the grounds: those that power symbols name, and those
    /// with a capacitor to ground. A voltage in its name does not make a net a supply: `5V_FB` and `SDA_1V8` have one
    /// too.
    pub fn supply_nets(&self, likely: impl IntoIterator<Item = NetId>) -> HashSet<NetId> {
        let named = |net: &NetId| self.is_ground(*net) || self.power_names.contains(&self.net(*net).short);
        let by_name = (0..self.nets.len() as u32).map(NetId).filter(named);
        let held = |net: &NetId| self.capacitors_to_ground(*net).next().is_some();
        by_name.chain(likely.into_iter().filter(held)).collect()
    }

    fn letters(&self, part: usize) -> &str {
        self.parts.get(part).map_or("", |p| letters(&p.reference))
    }

    /// The nets a part is on, without the grounds.
    fn nets_of(&self, part: usize) -> impl Iterator<Item = NetId> + '_ {
        let pins = self.parts.get(part).into_iter().flat_map(|p| &p.pins);
        pins.map(|p| p.net).filter(|n| !self.is_ground(*n))
    }

    fn rail(&self, net: NetId) -> Option<Rail> {
        if self.is_ground(net) {
            return None;
        }
        let with = |kind: PinKind| -> Vec<usize> {
            let mut l: Vec<usize> = self
                .on(net)
                .filter(|at| self.pin(*at).kind == kind)
                .map(|at| at.0)
                .collect();
            l.sort_unstable();
            l.dedup();
            l
        };
        let (takes, gives) = (with(PinKind::PowerIn), with(PinKind::PowerOut));
        let volts = self.net(net).volts;
        // One part with nothing but its capacitors is a supply made inside that part.
        let shared = self.on(net).any(|p| !takes.contains(&p.0) && self.letters(p.0) != "C") || takes.len() > 1;
        if volts.is_none() && gives.is_empty() && (takes.is_empty() || !shared) {
            return None;
        }
        let source = self.source(net, &gives);
        let mut loads: Vec<usize> = takes.into_iter().filter(|p| Some(*p) != source).collect();
        if loads.is_empty() {
            // The pins do not say, so it is most likely the chips.
            let chips = self.on(net).map(|p| p.0);
            loads.extend(chips.filter(|p| Some(*p) != source && CHIPS.contains(&self.letters(*p))));
            loads.sort_unstable();
            loads.dedup();
        }
        Some(Rail {
            net,
            volts,
            source,
            loads,
        })
    }

    /// The part that most likely feeds a net, with the parts that have a power output on it.
    fn source(&self, net: NetId, gives: &[usize]) -> Option<usize> {
        let feed = |list: &&[&str]| self.on(net).map(|p| p.0).find(|&p| list.contains(&self.letters(p)));
        // A jumper or a bead right behind a coil is where the net begins.
        let behind = |&p: &usize| {
            let others = self.nets_of(p).filter(|n| *n != net);
            let mut near = others.flat_map(|n| self.on(n));
            PASSERS.contains(&self.letters(p)) && near.any(|q| self.letters(q.0) == "L")
        };
        let coil = || feed(&FEEDS[0]).or_else(|| self.on(net).map(|p| p.0).find(behind));
        // A switching regulator only senses its output, and the current comes through its coil.
        let switches = |g: usize| {
            let own: HashSet<NetId> = self.nets_of(g).filter(|n| *n != net).collect();
            feed(&FEEDS[0]).filter(|&l| self.nets_of(l).any(|n| own.contains(&n)))
        };
        let gives = gives.first().map(|&g| switches(g).unwrap_or(g));
        gives.or_else(coil).or_else(|| FEEDS.iter().find_map(feed))
    }
}

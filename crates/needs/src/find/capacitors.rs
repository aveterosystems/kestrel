//! Every capacitor that no other finder took: at a supply pin, or at a pin it sets something at.
//!
//! Capacitors on a supply are dealt out the way designers do it: to the part they are drawn next to, a pin each before
//! any gets a second one, and the smallest first.

use std::collections::{BTreeMap, HashMap, HashSet};

use ecad_model::{NetId, Nm, PinKind};

use super::{
    Finder, Near,
    connectors::Use,
    stages::{OUTPUT_PINS, StageKind, pin_at},
};
use crate::circuit::{At, Sort};
use crate::rules_used::{
    BOOST_OUTPUT, BULK, CONVERTER_INPUT, CONVERTER_PARTS, CONVERTER_RESERVOIR, CORE_SUPPLY, DECOUPLING, REGULATOR,
    RESET, SUPPLY_ENTRY,
};
use crate::{Kind, Rule, Sure};

/// From here on a capacitor serves a whole part. STMicroelectronics AN4488, page 9, asks for one of 4.7 to 10 µF for
/// each package beside the 100 nF of each pin.
const LARGE: f64 = 4.7e-6;

/// Parts drawn closer than this are equally close: two steps of the grid. A rule of thumb.
const CLOSE: Nm = 5_080_000;

/// How many large capacitors stand at the input or output of a stage before others count as far away. A rule of thumb.
const STAGE_ROOM: usize = 4;

/// Up to here a capacitor that is the only one at a chip is there for its pins. The same page of AN4488.
const LARGEST_ALONE: f64 = 10e-6;

/// How many a chip gets besides one at each supply pin. The same page of AN4488.
const PER_PACKAGE: usize = 1;

/// Stands for a part on another sheet.
const ELSEWHERE: Nm = 10_000_000_000;

const RESET_PINS: &[&str] = &[
    "RESET", "RST", "NRST", "MCLR", "RSTB", "RESETN", "NRESET", "RSTN", "SRST", "RUN", "CHIP_PU",
];

/// The pin of the internal supply of a chip, which only its capacitor is on.
const CORE_PINS: &[&str] = &[
    "DEC", "VCAP", "VCORE", "VDDCORE", "REGN", "VREG", "INTVCC", "LDO", "CAP", "DECD", "DECN", "DECUSB",
];

/// A place where a capacitor may belong.
#[derive(Clone, Copy)]
struct Seat {
    at: At,
    /// The stage whose input or output it is.
    stage: Option<(usize, Kind)>,
}

impl Finder<'_> {
    pub(super) fn capacitors(&mut self) {
        let mut by_net: BTreeMap<NetId, Vec<usize>> = BTreeMap::new();
        let mut between = vec![];
        let free: Vec<usize> = self.circuit.all(Sort::Capacitor).filter(|&c| self.is_free(c)).collect();
        for part in free {
            match self.circuit.above_ground(part) {
                Some(net) => {
                    let damper = self.damper(part, net);
                    if let Some((resistor, _)) = damper {
                        self.at_damped(resistor, part, net);
                    }
                    let net = damper.map_or(net, |(_, supply)| supply);
                    by_net.entry(net).or_default().push(part);
                }
                None => between.push(part),
            }
        }
        for (net, parts) in by_net {
            let seats = self.seats(net);
            if seats.is_empty() {
                parts.into_iter().for_each(|part| self.at_signal(part, net));
            } else {
                self.deal(&parts, &seats);
            }
        }
        between.into_iter().for_each(|part| self.between_pins(part));
    }

    /// The pins on a net that take or give a supply.
    fn seats(&self, net: NetId) -> Vec<Seat> {
        let mut seats: Vec<Seat> = vec![];
        for (place, stage) in self.stages.iter().enumerate() {
            let kind = match net {
                _ if stage.outputs.contains(&net) => Kind::Output,
                _ if stage.inputs.contains(&net) => Kind::Input,
                _ => continue,
            };
            seats.extend(pin_at(self.circuit, stage, net).map(|at| Seat {
                at,
                stage: Some((place, kind)),
            }));
        }
        // The current of a converter comes through its coil, and its own pin there only looks on.
        let is_known = |seats: &[Seat], at: At| {
            let has_coil = |s: &Seat| s.stage.is_some_and(|(stage, _)| self.stages[stage].kind.has_coil());
            seats.iter().any(|s| s.at == at || s.at.0 == at.0 && has_coil(s))
        };
        let is_supply = self.is_supply(net);
        for at in self.circuit.of_sort(net, Sort::Chip) {
            let pin = self.circuit.pin(at);
            let is_power = matches!(pin.kind, PinKind::PowerIn | PinKind::PowerOut);
            if (is_power || pin.is_supply_name()) && !is_known(&seats, at) {
                seats.push(Seat { at, stage: None });
            }
        }
        let has_chip = !seats.is_empty();
        for at in self.circuit.of_sort(net, Sort::Connector) {
            let is_for_programmer = has_chip && self.use_of(at.0) == Use::Programming;
            if (is_supply || self.circuit.pin(at).is_supply_name()) && !is_for_programmer {
                seats.push(Seat { at, stage: None });
            }
        }
        seats
    }

    /// Gives each capacitor on a supply its pin, the large ones apart from the small ones.
    fn deal(&mut self, parts: &[usize], seats: &[Seat]) {
        let is_large = |part: &usize| self.circuit.part(*part).amount.is_some_and(|farads| farads >= LARGE);
        let (large, small): (Vec<usize>, Vec<usize>) = parts.iter().partition(|part| is_large(part));
        // A net inside one part needs no reservoir beside its capacitor.
        let owners: HashSet<usize> = seats.iter().map(|s| s.at.0).collect();
        let mut served = HashSet::new();
        for (group, is_bulk) in [(small, false), (large, owners.len() > 1)] {
            for (owner, mut group) in self.owners(&group, seats, is_bulk) {
                let is_first = served.insert(owner) && self.circuit.sort(owner) == Sort::Chip;
                let amount = |part: usize| self.circuit.part(part).amount.unwrap_or(0.0);
                group.sort_by(|a, b| amount(*a).total_cmp(&amount(*b)));
                let own: Vec<Seat> = seats.iter().copied().filter(|s| s.at.0 == owner).collect();
                let mut used = vec![0; own.len()];
                let output = (0..own.len()).find(|&k| self.makes_own(&own, k));
                // The largest one keeps the regulator inside the part stable.
                if let Some((k, part)) = output.and_then(|k| Some((k, group.pop()?))) {
                    used[k] += 1;
                    self.at_supply(part, own[k], false, seats.len() == 1);
                }
                for part in group {
                    let nearest = (0..own.len()).min_by_key(|&k| (used[k], self.drawn_from(part, own[k].at)));
                    let Some(k) = nearest else { continue };
                    used[k] += 1;
                    let is_alone = is_first && used.iter().sum::<usize>() == 1 && amount(part) <= LARGEST_ALONE;
                    self.at_supply(part, own[k], is_bulk && !is_alone, seats.len() == 1);
                }
            }
        }
    }

    /// Whether a part makes a supply at this pin that it takes in again at others.
    fn makes_own(&self, own: &[Seat], k: usize) -> bool {
        let pin = self.circuit.pin(own[k].at);
        let is_output = pin.kind == PinKind::PowerOut || pin.says(&["OUT", "VOUT"]);
        is_output && own.len() > 1 && own[k].stage.is_none()
    }

    /// Which part each capacitor belongs to, those drawn closest first.
    fn owners(&self, group: &[usize], seats: &[Seat], is_bulk: bool) -> BTreeMap<usize, Vec<usize>> {
        let mut places: BTreeMap<usize, usize> = BTreeMap::new();
        for seat in seats {
            *places.entry(seat.at.0).or_default() += 1;
        }
        let gap = |part: usize, owner: usize| {
            let own = seats.iter().filter(|s| s.at.0 == owner);
            own.map(|s| self.drawn_from(part, s.at))
                .min()
                .unwrap_or(Nm::MAX)
                .clamp(CLOSE, ELSEWHERE)
        };
        let gaps: HashMap<(usize, usize), Nm> = group
            .iter()
            .flat_map(|&part| places.keys().map(move |&owner| (part, owner)))
            .map(|(part, owner)| ((part, owner), gap(part, owner)))
            .collect();
        let makers: HashSet<usize> = seats.iter().filter(|s| s.stage.is_some()).map(|s| s.at.0).collect();
        let mut order = group.to_vec();
        order.sort_by_key(|&part| places.keys().map(|&owner| gaps[&(part, owner)]).min());
        let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for part in order {
            let lacks = places.iter().any(|(&owner, &pins)| {
                self.circuit.sort(owner) == Sort::Chip && out.get(&owner).map_or(0, Vec::len) < pins + PER_PACKAGE
            });
            // A part with one at each pin already counts as twice as far away, and so on. A row that is drawn apart
            // from everything is dealt out evenly that way, and what stands right at a part stays with it.
            let cost = |owner: usize| {
                let room = match is_bulk {
                    true if makers.contains(&owner) => STAGE_ROOM,
                    true => 1,
                    false => places[&owner],
                };
                let has = out.get(&owner).map_or(0, Vec::len);
                gaps[&(part, owner)] * (1 + (has + 1).saturating_sub(room) as Nm)
            };
            // A connector that only passes the supply on gets a small one once every chip has its own.
            let waits = |owner: usize| !is_bulk && lacks && self.use_of(owner) == Use::Power;
            // Where nothing is drawn, a stage needs one most, and a connector least.
            let rank = |owner: usize| (!makers.contains(&owner), self.circuit.sort(owner) == Sort::Connector);
            if let Some(owner) = places
                .keys()
                .copied()
                .min_by_key(|&owner| (waits(owner), cost(owner), rank(owner)))
            {
                out.entry(owner).or_default().push(part);
            }
        }
        out
    }

    fn at_supply(&mut self, part: usize, seat: Seat, is_bulk: bool, is_only: bool) {
        let pin = self.circuit.pin_text(seat.at);
        let is_near = self.drawn_from(part, seat.at) < ELSEWHERE;
        let sure = match (is_only, is_near) {
            (true, _) => Sure::Certain,
            (_, true) => Sure::Likely,
            _ => Sure::Unsure,
        };
        if let Some((stage, kind)) = seat.stage {
            self.at_stage.push((part, stage));
            self.near(self.of_stage(part, seat.at, (stage, kind), sure));
            return;
        }
        let is_core = self.circuit.pin(seat.at).says(CORE_PINS);
        let is_chip = self.circuit.sort(seat.at.0) == Sort::Chip;
        let (kind, limit, weight, why, rule) = match (is_bulk, is_core) {
            (true, _) => (
                Kind::Bulk,
                50_800_000,
                0.4,
                format!("is the bulk capacitor at {pin}"),
                &BULK,
            ),
            // A small one has to be at the chip as well, but nobody knows here how far behind the connector that is.
            _ if !is_chip => (Kind::Decoupling, 50_800_000, 0.4, format!("decouples {pin}"), &BULK),
            (_, true) => (
                Kind::Decoupling,
                6_000_000,
                0.9,
                format!("holds the internal supply at {pin}"),
                &CORE_SUPPLY,
            ),
            _ => (
                Kind::Decoupling,
                6_000_000,
                0.9,
                format!("decouples {pin}"),
                &DECOUPLING,
            ),
        };
        // What a connector feeds is further away than its own pins, so a capacitor too far from them is too far from
        // that too. Where the supply comes in it is the other way round, and no source has a figure.
        let is_entry = !is_chip && self.use_of(seat.at.0) == Use::Power;
        self.near(Near {
            kind,
            part,
            to: seat.at,
            limit: (!is_entry).then_some(limit),
            weight,
            why,
            sure,
            rule: match is_entry {
                true => is_bulk.then_some(&SUPPLY_ENTRY),
                false => Some(rule),
            },
        });
    }

    fn of_stage(&self, part: usize, to: At, (stage, kind): (usize, Kind), sure: Sure) -> Near {
        let stage = &self.stages[stage];
        let (rule, limit): (Option<&'static Rule>, Option<Nm>) = match (stage.kind, kind) {
            (StageKind::Boost, Kind::Output) => (Some(&BOOST_OUTPUT), None),
            (StageKind::Linear, _) => (Some(&REGULATOR), Some(10_000_000)),
            (StageKind::Reference | StageKind::Switch, _) => (None, None),
            (StageKind::Buck | StageKind::BuckBoost, Kind::Input) => (Some(&CONVERTER_RESERVOIR), Some(20_000_000)),
            (_, Kind::Input) => (Some(&CONVERTER_INPUT), None),
            _ => (Some(&CONVERTER_PARTS), None),
        };
        // The capacitor in the hot loop goes first: at the input of a buck, at the output of a boost converter.
        let is_hot = match stage.kind {
            StageKind::Buck => kind == Kind::Input,
            StageKind::Boost => kind == Kind::Output,
            StageKind::BuckBoost => true,
            StageKind::Linear | StageKind::Reference | StageKind::Switch => false,
        };
        let side = if kind == Kind::Input { "input" } else { "output" };
        let (what, chip) = (stage.kind.text(), self.circuit.name(stage.chip));
        Near {
            kind,
            part,
            to,
            limit,
            weight: if is_hot { 1.0 } else { 0.7 },
            why: format!("is at the {side} of the {what} {chip}"),
            sure,
            rule,
        }
    }

    /// A capacitor from a signal to ground.
    fn at_signal(&mut self, part: usize, net: NetId) {
        let is_reset = |at: &At| self.circuit.pin(*at).says(RESET_PINS);
        let reset = self.nearest(part, self.circuit.on(net).filter(|at| at.0 != part).filter(is_reset));
        let chip = || {
            let own = self.nearest(part, self.circuit.of_sort(net, Sort::Chip));
            own.or_else(|| self.behind_resistor(part, net))
        };
        let connector = || self.nearest(part, self.circuit.of_sort(net, Sort::Connector));
        let (to, kind, limit, why, rule) = if let Some(to) = reset {
            let why = format!("holds {}", self.circuit.pin_text(to));
            let limit = (self.circuit.sort(to.0) == Sort::Chip).then_some(6_000_000);
            (to, Kind::Reset, limit, why, Some(&RESET))
        } else if let Some(to) = chip() {
            (
                to,
                Kind::Setting,
                None,
                format!("belongs at {}", self.circuit.pin_text(to)),
                None,
            )
        } else if let Some(to) = connector() {
            let is_shield = self.circuit.pin(to).is_shield();
            let kind = if is_shield { Kind::Group } else { Kind::Setting };
            (
                to,
                kind,
                None,
                format!("belongs at {}", self.circuit.pin_text(to)),
                None,
            )
        } else {
            return;
        };
        self.near(Near {
            kind,
            part,
            to,
            limit,
            weight: 0.6,
            why,
            sure: Sure::Likely,
            rule,
        });
    }

    /// The pin of a chip that a capacitor and a resistor in a row lead to.
    fn behind_resistor(&self, part: usize, net: NetId) -> Option<At> {
        let others: Vec<usize> = self.circuit.on(net).map(|at| at.0).filter(|p| *p != part).collect();
        let [resistor] = others[..] else { return None };
        let far = self.circuit.across(resistor, net)?;
        let is_line = self.circuit.sort(resistor) == Sort::Resistor && !self.supply_nets.contains(&far);
        self.nearest(part, self.circuit.of_sort(far, Sort::Chip).filter(|_| is_line))
    }

    /// A capacitor between two pins of one chip, neither of them a ground.
    fn between_pins(&mut self, part: usize) {
        let Some([a, b]) = self.circuit.ends(part) else { return };
        let both = self
            .circuit
            .of_sort(a, Sort::Chip)
            .find_map(|one| Some((one, self.circuit.pin_on(one.0, b)?)));
        let Some((one, other)) = both else { return };
        // The net with less on it is the one the capacitor is there for.
        let size = |at: At| self.circuit.net(self.circuit.pin(at).net).pins.len();
        let to = if size(other) < size(one) { other } else { one };
        let is_output = self.circuit.pin(to).says(OUTPUT_PINS) || self.circuit.pin(to).is_supply_name();
        self.near(Near {
            kind: if is_output { Kind::Decoupling } else { Kind::Setting },
            part,
            to,
            limit: None,
            weight: 0.6,
            why: format!(
                "is between {} and {}",
                self.circuit.pin_text(one),
                self.circuit.pin_text(other)
            ),
            sure: Sure::Likely,
            rule: None,
        });
    }
}

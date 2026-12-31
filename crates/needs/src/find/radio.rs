//! Antennas, and the parts that match them, in order from the antenna to the chip.

use ecad_model::{NetId, Nm};

use super::{Finder, Near};
use crate::circuit::{At, Sort};
use crate::rules_used::{FEED, MATCHING, MODULE_ANTENNA};
use crate::{Ask, Kind, Sure};

/// Connectors that an antenna or its cable goes to.
const COAXIAL: &[&str] = &["coaxial", "u.fl", "ipex", "_sma", ":sma", "mmcx", "mhf"];

/// Radio modules that carry their own antenna, as their type names have it.
const MODULES: &[&str] = &[
    "wroom",
    "wrover",
    "esp32-c3-mini",
    "esp32-s3-mini",
    "esp32-mini",
    "bm15",
    "bm83",
    "esp-12",
    "esp-07",
    "rf_module:",
];

const RADIO_PINS: &[&str] = &["ANT", "RF", "LNA", "NFC", "RFIO", "RFO", "RFI", "RFOUT", "RFIN"];

/// What the figure of the keepout zone has on each side of the antenna of a module, see [`MODULE_ANTENNA`].
const MODULE_ROOM: Nm = 15_000_000;

/// A matching network has fewer stages than this.
const MOST_STEPS: usize = 6;

impl Finder<'_> {
    pub(super) fn radio(&mut self) {
        let is_coaxial = |p: &usize| {
            let about = &self.circuit.part(*p).about;
            self.circuit.sort(*p) == Sort::Connector && COAXIAL.iter().any(|name| about.contains(name))
        };
        let antennas =
            (0..self.circuit.parts.len()).filter(|p| self.circuit.sort(*p) == Sort::Antenna || is_coaxial(p));
        for antenna in antennas.collect::<Vec<_>>() {
            self.antenna(antenna);
        }
        self.tuning();
        self.modules();
    }

    fn antenna(&mut self, antenna: usize) {
        let pins = 0..self.circuit.part(antenna).pins.len();
        let feed = pins
            .map(|k| (antenna, k))
            .find(|&at| !self.circuit.is_ground(self.circuit.pin(at).net));
        let Some(feed) = feed else { return };
        let (passed, chip) = self.path_from(feed);
        let name = self.circuit.name(antenna).to_owned();
        let mut last = feed;
        for &(part, into) in &passed {
            self.near(Near {
                kind: Kind::Matching,
                part,
                to: last,
                limit: None,
                weight: 0.8,
                why: format!("matches the antenna {name}"),
                sure: Sure::Likely,
                rule: Some(&MATCHING),
            });
            // What goes to ground leaves the line where it is.
            last = into.unwrap_or(last);
        }
        if let Some(chip) = chip {
            self.near(Near {
                kind: Kind::Matching,
                part: chip.0,
                to: last,
                limit: None,
                weight: 1.0,
                why: format!("has a short line to {name}"),
                sure: Sure::Likely,
                rule: Some(&FEED),
            });
        }
        if let Some(chip) = chip.filter(|_| !passed.is_empty()) {
            let own = |&(part, into): &(usize, Option<At>)| into.or(Some((part, 0)));
            let pads = std::iter::once(feed).chain(passed.iter().filter_map(own)).chain([chip]);
            let pads = pads.map(|at| self.circuit.pin_name(at)).collect();
            let reason = format!(
                "The matching between {name} and {}, in its order.",
                self.circuit.pin_text(chip)
            );
            self.found(
                Kind::Matching,
                Ask::Order { pads },
                reason,
                Sure::Likely,
                Some(&MATCHING),
            );
        }
        if self.circuit.sort(antenna) == Sort::Antenna {
            self.at_edge(
                antenna,
                format!("{name} is an antenna. At least 15 mm around it stays clear."),
            );
        }
    }

    /// The parts from an antenna to its chip, each with the pin on its far side if the line goes through it.
    fn path_from(&self, feed: At) -> (Vec<(usize, Option<At>)>, Option<At>) {
        let mut passed: Vec<(usize, Option<At>)> = vec![];
        let mut net = self.circuit.pin(feed).net;
        for _ in 0..MOST_STEPS {
            let is_new = |p: &usize| *p != feed.0 && passed.iter().all(|(known, _)| known != p);
            let small = self.circuit.on(net).map(|at| at.0).filter(is_new);
            let small =
                small.filter(|&p| matches!(self.circuit.sort(p), Sort::Capacitor | Sort::Coil | Sort::Resistor));
            let small: Vec<(usize, NetId)> = small.filter_map(|p| Some((p, self.circuit.across(p, net)?))).collect();
            let grounded = small.iter().filter(|(_, far)| self.circuit.is_ground(*far));
            passed.extend(grounded.map(|(part, _)| (*part, None)));
            if let Some(chip) = self.circuit.of_sort(net, Sort::Chip).next() {
                return (passed, Some(chip));
            }
            let Some(&(part, far)) = small
                .iter()
                .find(|(_, far)| !self.circuit.is_ground(*far) && !self.is_supply(*far))
            else {
                break;
            };
            passed.push((part, self.circuit.pin_on(part, far)));
            net = far;
        }
        (passed, None)
    }

    /// Capacitors that tune a loop on the pins of a chip, such as those of near field communication.
    fn tuning(&mut self) {
        let chips = self
            .circuit
            .all(Sort::Chip)
            .flat_map(|c| (0..self.circuit.part(c).pins.len()).map(move |k| (c, k)));
        let pins: Vec<At> = chips.filter(|&at| self.circuit.pin(at).says(RADIO_PINS)).collect();
        for pin in pins {
            let net = self.circuit.pin(pin).net;
            if self.supply_nets.contains(&net) {
                continue;
            }
            let to = self.circuit.of_sort(net, Sort::Connector).next().unwrap_or(pin);
            let parts: Vec<usize> = self
                .circuit
                .capacitors_to_ground(net)
                .filter(|&c| self.is_free(c))
                .collect();
            for part in parts {
                self.near(Near {
                    kind: Kind::Matching,
                    part,
                    to,
                    limit: None,
                    weight: 0.6,
                    why: format!("tunes the antenna at {}", self.circuit.pin_text(pin)),
                    sure: Sure::Likely,
                    rule: Some(&MATCHING),
                });
            }
        }
    }

    fn modules(&mut self) {
        let is_module = |p: &usize| MODULES.iter().any(|name| self.circuit.part(*p).about.contains(name));
        for part in self.circuit.all(Sort::Chip).filter(is_module).collect::<Vec<_>>() {
            let reason = format!("{} carries its own antenna.", self.circuit.name(part));
            self.at_edge(part, reason);
            let ask = Ask::Apart {
                part: self.circuit.id(part),
                from: None,
                least: MODULE_ROOM,
            };
            let reason =
                "Copper there weakens the signal: a rule area on all layers keeps it out, up to the edge of the \
                          board where that is nearer."
                    .to_owned();
            self.found(Kind::Antenna, ask, reason, Sure::Likely, Some(&MODULE_ANTENNA));
        }
    }

    fn at_edge(&mut self, part: usize, reason: String) {
        let ask = Ask::Edge {
            part: self.circuit.id(part),
        };
        self.found(Kind::Antenna, ask, reason, Sure::Likely, Some(&MODULE_ANTENNA));
    }
}

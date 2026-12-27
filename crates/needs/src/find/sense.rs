//! Resistors that a current is measured by, and the two pins that measure it.

use ecad_model::NetId;

use super::{Finder, Near};
use crate::circuit::{At, Sort};
use crate::rules_used::SENSE;
use crate::{Ask, Kind, Spot, Sure};

/// More than this loses too much of the supply it stands in.
const MOST_OHMS: f64 = 0.5;

/// Filter resistors in front of the pins are far larger than the one that measures, and smaller than this.
const MOST_FILTER_OHMS: f64 = 1000.0;

impl Finder<'_> {
    pub(super) fn sense(&mut self) {
        let is_small = |r: &usize| {
            let ohms = self.circuit.part(*r).amount;
            ohms.is_some_and(|ohms| ohms > 0.0 && ohms <= MOST_OHMS)
        };
        for resistor in self.circuit.all(Sort::Resistor).filter(is_small).collect::<Vec<_>>() {
            let Some(ends) = self.circuit.ends(resistor) else {
                continue;
            };
            if let Some((one, other)) = self.measuring(ends, resistor) {
                self.kelvin(resistor, [(ends[0], one), (ends[1], other)]);
            }
        }
    }

    /// The two pins of one chip that are named as a pair, one behind each end.
    fn measuring(&self, ends: [NetId; 2], resistor: usize) -> Option<(At, At)> {
        let [first, second] = ends.map(|net| self.behind(net, resistor));
        first.iter().find_map(|&one| {
            let (name, sign) = self.circuit.pin(one).signed().filter(|(name, _)| !name.is_empty())?;
            let other = second.iter().find(|other| {
                let is_partner = self
                    .circuit
                    .pin(**other)
                    .signed()
                    .is_some_and(|(n, s)| n == name && s != sign);
                other.0 == one.0 && is_partner
            });
            Some((one, *other?))
        })
    }

    /// The pins of chips on a net, or behind one filter resistor.
    fn behind(&self, net: NetId, resistor: usize) -> Vec<At> {
        let direct = self.circuit.of_sort(net, Sort::Chip);
        let filters = self.circuit.of_sort(net, Sort::Resistor).filter(|at| {
            at.0 != resistor
                && self
                    .circuit
                    .part(at.0)
                    .amount
                    .is_some_and(|ohms| ohms <= MOST_FILTER_OHMS)
        });
        let far = filters.filter_map(|at| self.circuit.across(at.0, net));
        let far = far.filter(|net| !self.circuit.is_ground(*net) && !self.is_supply(*net));
        direct
            .chain(far.flat_map(|net| self.circuit.of_sort(net, Sort::Chip)))
            .collect()
    }

    fn kelvin(&mut self, resistor: usize, ends: [(NetId, At); 2]) {
        self.taken.insert(resistor);
        for (net, to) in ends {
            self.filter(resistor, net, to);
            let Some(own) = self.circuit.pin_on(resistor, net) else {
                continue;
            };
            let ask = Ask::Near {
                what: Spot::Pin(self.circuit.pin_name(own)),
                to: self.circuit.pin_name(to),
                limit: None,
                weight: 0.6,
            };
            let reason = format!(
                "{} measures a current for {}. Its sense lines start at the pads of the resistor and run side by side.",
                self.circuit.name(resistor),
                self.circuit.pin_text(to)
            );
            self.found(Kind::Sense, ask, reason, Sure::Certain, Some(&SENSE));
        }
    }

    /// The resistor between the one that measures and a pin, if there is one.
    fn filter(&mut self, resistor: usize, net: NetId, to: At) {
        let far = self.circuit.pin(to).net;
        let mut filters = self.circuit.of_sort(far, Sort::Resistor).map(|at| at.0);
        let filter = filters.find(|&r| r != resistor && self.circuit.across(r, far) == Some(net));
        let Some(part) = filter else { return };
        self.near(Near {
            kind: Kind::Setting,
            part,
            to,
            limit: None,
            weight: 0.6,
            why: format!("filters the current sense at {}", self.circuit.pin_text(to)),
            sure: Sure::Certain,
            rule: Some(&SENSE),
        });
    }
}

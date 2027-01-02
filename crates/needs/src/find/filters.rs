//! A coil that a chip drives without being a converter known by its pins, and the filter behind it: the outputs of an
//! amplifier that switches, or a converter whose symbol doesn't name its pins.
//!
//! The capacitors of a filter make it together with the coil, and not with the connector that the net goes on to.

use ecad_model::NetId;

use super::{Finder, Near, stages::is_held};
use crate::circuit::{At, Sort};
use crate::rules_used::OUTPUT_FILTER;
use crate::{Kind, Sure};

impl Finder<'_> {
    pub(super) fn filters(&mut self) {
        let coils: Vec<usize> = self
            .circuit
            .all(Sort::Coil)
            .filter(|&coil| self.is_free(coil))
            .collect();
        for coil in coils {
            let Some([a, b]) = self.circuit.ends(coil) else {
                continue;
            };
            let ways = [(a, b), (b, a)].into_iter();
            let mut driven = ways.filter_map(|(from, to)| Some((self.driver(from)?, to)));
            if let Some((driver, behind)) = driven.find(|(_, behind)| self.is_filtered(*behind)) {
                self.driven(coil, driver);
                self.behind_coil(coil, behind);
            }
        }
    }

    /// The pin of the one chip on a net that swings: no supply, and with no capacitor that would hold it.
    fn driver(&self, net: NetId) -> Option<At> {
        let mut chips = self.circuit.of_sort(net, Sort::Chip);
        let first = chips.next()?;
        let is_alone = chips.all(|at| at.0 == first.0) && self.circuit.of_sort(net, Sort::Connector).next().is_none();
        let swings = !self.circuit.is_ground(net) && !self.is_supply(net) && !is_held(self.circuit, net);
        (is_alone && swings).then_some(first)
    }

    /// Whether a net has capacitors that aren't there for the pins of a chip.
    fn is_filtered(&self, net: NetId) -> bool {
        self.circuit.capacitors_to_ground(net).next().is_some()
            && self.circuit.of_sort(net, Sort::Chip).next().is_none()
    }

    fn driven(&mut self, coil: usize, driver: At) {
        self.near(Near {
            kind: Kind::Inductor,
            part: coil,
            to: driver,
            limit: None,
            weight: 0.8,
            why: format!("is driven by {}", self.circuit.pin_text(driver)),
            sure: Sure::Likely,
            rule: Some(&OUTPUT_FILTER),
        });
    }

    /// The capacitors behind a coil, and those with a resistor in a row that damp it.
    fn behind_coil(&mut self, coil: usize, net: NetId) {
        let Some(to) = self.circuit.pin_on(coil, net) else {
            return;
        };
        let name = self.circuit.name(coil).to_owned();
        let own: Vec<usize> = self
            .circuit
            .capacitors_to_ground(net)
            .filter(|&c| self.is_free(c))
            .collect();
        for part in own {
            self.near(Near {
                kind: Kind::Output,
                part,
                to,
                limit: None,
                weight: 0.7,
                why: format!("filters together with {name}"),
                sure: Sure::Likely,
                rule: Some(&OUTPUT_FILTER),
            });
        }
        let resistors: Vec<usize> = self.circuit.of_sort(net, Sort::Resistor).map(|at| at.0).collect();
        for resistor in resistors.into_iter().filter(|&r| self.is_free(r)).collect::<Vec<_>>() {
            let Some((middle, capacitor)) = self.damping(resistor, net) else {
                continue;
            };
            let Some(end) = self.circuit.pin_on(resistor, middle) else {
                continue;
            };
            for (part, to) in [(resistor, to), (capacitor, end)] {
                self.near(Near {
                    kind: Kind::Snubber,
                    part,
                    to,
                    limit: None,
                    weight: 0.5,
                    why: format!("damps the filter of {name}"),
                    sure: Sure::Likely,
                    rule: Some(&OUTPUT_FILTER),
                });
            }
        }
    }

    /// The capacitor to ground behind a resistor, with the net between them that nothing else is on.
    fn damping(&self, resistor: usize, net: NetId) -> Option<(NetId, usize)> {
        let middle = self.circuit.across(resistor, net)?;
        let mut others = self.circuit.on(middle).map(|at| at.0).filter(|&part| part != resistor);
        let (capacitor, None) = (others.next()?, others.next()) else {
            return None;
        };
        let is_there = self.circuit.above_ground(capacitor) == Some(middle)
            && self.circuit.sort(capacitor) == Sort::Capacitor
            && self.is_free(capacitor);
        is_there.then_some((middle, capacitor))
    }
}

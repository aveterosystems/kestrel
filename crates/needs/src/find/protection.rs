//! Protection against electrostatic discharge: at the connector, and passed before the chip.

use ecad_model::NetId;

use super::{Finder, Near};
use crate::circuit::{At, Sort};
use crate::rules_used::PROTECTION;
use crate::{Ask, Kind, Sure};

impl Finder<'_> {
    pub(super) fn protection(&mut self) {
        for protector in self.circuit.all(Sort::Protector).collect::<Vec<_>>() {
            let mut nets: Vec<NetId> = vec![];
            for pin in &self.circuit.part(protector).pins {
                if !self.circuit.is_ground(pin.net) && !nets.contains(&pin.net) {
                    nets.push(pin.net);
                }
            }
            // An array for several lines takes a supply as well, which is not what it protects.
            if nets.len() > 1 {
                nets.retain(|net| !self.is_supply(*net));
            }
            for net in nets {
                self.line(protector, net);
            }
        }
    }

    fn line(&mut self, protector: usize, net: NetId) {
        let (Some(connector), Some(own)) = (
            self.reached(net, Sort::Connector, protector),
            self.circuit.pin_on(protector, net),
        ) else {
            return;
        };
        let name = self.circuit.name(protector).to_owned();
        if self.is_free(protector) {
            self.near(Near {
                kind: Kind::Protection,
                part: protector,
                to: connector,
                limit: None,
                weight: 0.8,
                why: format!(
                    "protects the lines of {} from discharges",
                    self.circuit.name(connector.0)
                ),
                sure: Sure::Certain,
                rule: Some(&PROTECTION),
            });
        }
        let chip = self.reached(net, Sort::Chip, protector);
        let pads = [Some(connector), Some(own), chip].into_iter().flatten();
        let ask = Ask::Order {
            pads: pads.map(|at| self.circuit.pin_name(at)).collect(),
        };
        let reason = match chip {
            Some(chip) => format!(
                "The line from {} passes {name} before it gets to {}.",
                self.circuit.pin_text(connector),
                self.circuit.pin_text(chip)
            ),
            None => format!(
                "The line from {} passes {name} first.",
                self.circuit.pin_text(connector)
            ),
        };
        self.found(Kind::Protection, ask, reason, Sure::Certain, Some(&PROTECTION));
    }

    /// The pin of such a part on a net, or behind one part in series.
    fn reached(&self, net: NetId, sort: Sort, but: usize) -> Option<At> {
        if let Some(at) = self.circuit.of_sort(net, sort).find(|at| at.0 != but) {
            return Some(at);
        }
        let passes = |p: usize| match self.circuit.sort(p) {
            Sort::Bead | Sort::Fuse | Sort::Jumper | Sort::Coil => true,
            // Larger ones pull the line somewhere, and small capacitors in series keep out a steady voltage.
            Sort::Resistor => self.circuit.part(p).amount.is_some_and(|ohms| ohms <= 1000.0),
            Sort::Capacitor => true,
            _ => false,
        };
        let far = self.circuit.on(net).filter(|at| passes(at.0));
        let far = far.filter_map(|at| self.circuit.across(at.0, net));
        far.filter(|n| !self.circuit.is_ground(*n) && !self.is_supply(*n))
            .find_map(|n| self.circuit.of_sort(n, sort).find(|at| at.0 != but))
    }
}

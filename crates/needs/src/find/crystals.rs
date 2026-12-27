//! Crystals: close to the oscillator, with their capacitors and resistors.

use ecad_model::{NetId, Nm};

use super::{Finder, Near};
use crate::circuit::{At, Sort};
use crate::rules_used::{CRYSTAL, CRYSTAL_SERIES};
use crate::{Ask, Kind, Spot, Sure};

/// See [`CRYSTAL`].
const LONGEST: Nm = 12_000_000;

impl Finder<'_> {
    pub(super) fn crystals(&mut self) {
        let crystals: Vec<usize> = self.circuit.all(Sort::Crystal).collect();
        for crystal in crystals {
            let mut nets: Vec<NetId> = self.circuit.part(crystal).pins.iter().map(|p| p.net).collect();
            nets.sort_unstable();
            nets.dedup();
            nets.retain(|net| !self.circuit.is_ground(*net));
            // The case may have pins as well, but those are grounded or go nowhere.
            nets.retain(|net| self.circuit.net(*net).pins.len() > 1);
            if nets.len() == 2 {
                self.crystal(crystal, [nets[0], nets[1]]);
            }
        }
    }

    fn crystal(&mut self, crystal: usize, nets: [NetId; 2]) {
        let ends = nets.map(|net| self.oscillator(net));
        for (net, (oscillator, series)) in nets.into_iter().zip(ends) {
            let Some(own) = self.circuit.pin_on(crystal, net) else {
                continue;
            };
            self.load_capacitors(crystal, own, net);
            let Some(to) = oscillator else { continue };
            self.taken.insert(crystal);
            let ask = Ask::Near {
                what: Spot::Pin(self.circuit.pin_name(own)),
                to: self.circuit.pin_name(to),
                limit: Some(LONGEST),
                weight: 0.8,
            };
            let reason = format!(
                "{} is the crystal at {}.",
                self.circuit.name(crystal),
                self.circuit.pin_text(to)
            );
            self.found(Kind::Crystal, ask, reason, Sure::Certain, Some(&CRYSTAL));
            if let Some(resistor) = series {
                self.near(Near {
                    kind: Kind::CrystalResistor,
                    part: resistor,
                    to,
                    limit: None,
                    weight: 0.6,
                    why: "limits the drive of the crystal".into(),
                    sure: Sure::Certain,
                    rule: Some(&CRYSTAL_SERIES),
                });
            }
        }
        self.across_crystal(crystal, nets);
    }

    /// The chip that a side of a crystal leads to, and the resistor on the way there.
    fn oscillator(&self, net: NetId) -> (Option<At>, Option<usize>) {
        if let Some(at) = self.circuit.of_sort(net, Sort::Chip).next() {
            return (Some(at), None);
        }
        let through = self.circuit.of_sort(net, Sort::Resistor).find_map(|at| {
            let far = self.circuit.across(at.0, net)?;
            let chip = self.circuit.of_sort(far, Sort::Chip).next()?;
            (!self.circuit.is_ground(far) && !self.is_supply(far)).then_some((chip, at.0))
        });
        through.map_or((None, None), |(chip, resistor)| (Some(chip), Some(resistor)))
    }

    fn load_capacitors(&mut self, crystal: usize, own: At, net: NetId) {
        let loads: Vec<usize> = self.circuit.capacitors_to_ground(net).collect();
        for part in loads {
            self.near(Near {
                kind: Kind::CrystalCapacitor,
                part,
                to: own,
                limit: None,
                weight: 0.7,
                why: format!("loads the crystal {}", self.circuit.name(crystal)),
                sure: Sure::Certain,
                rule: Some(&CRYSTAL),
            });
        }
    }

    /// The resistor that keeps the oscillator in its linear range.
    fn across_crystal(&mut self, crystal: usize, nets: [NetId; 2]) {
        let both = self.circuit.of_sort(nets[0], Sort::Resistor).map(|at| at.0);
        let both: Vec<usize> = both
            .filter(|&r| self.circuit.across(r, nets[0]) == Some(nets[1]))
            .collect();
        for part in both {
            let Some(to) = self.circuit.pin_on(crystal, nets[0]) else {
                continue;
            };
            self.near(Near {
                kind: Kind::CrystalResistor,
                part,
                to,
                limit: None,
                weight: 0.5,
                why: format!("is across the crystal {}", self.circuit.name(crystal)),
                sure: Sure::Certain,
                rule: Some(&CRYSTAL),
            });
        }
    }
}

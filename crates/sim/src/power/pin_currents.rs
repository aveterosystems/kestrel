//! What flows through each pin of the parts that give or take current.

use super::NOTHING;
use super::network::{Ends, Network};

/// The current from one pin of a part into the board. Below zero it leaves the board there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PinCurrent {
    pub part: String,
    pub pad: String,
    pub amps: f64,
}

impl Network {
    /// `x` is the drop of every value from its voltage at rest, and `amps` what each load draws. A pin that belongs to
    /// several sources or loads comes up once for each.
    pub(super) fn pin_currents(&self, x: &[f64], amps: &[f64]) -> Vec<PinCurrent> {
        let mut out = Vec::new();
        let mut side = |pins: &[usize], amps: &dyn Fn(usize) -> f64| {
            for contact in pins.iter().map(|&c| &self.contacts[c]) {
                if let Some((part, pad)) = &contact.pin {
                    out.push(PinCurrent {
                        part: part.clone(),
                        pad: pad.clone(),
                        amps: amps(contact.node),
                    });
                }
            }
        };
        let mut both = |ends: &Ends, ohms: f64, total: f64| match ends.joined {
            Some((from, to)) => {
                let through = |inside: usize| move |pin: usize| (x[inside] - x[pin]) / ohms.max(NOTHING);
                side(&ends.from, &through(from));
                if let Some(to) = to {
                    side(&ends.to, &through(to));
                }
            }
            None => {
                side(&ends.from, &|_| -total / ends.from.len() as f64);
                side(&ends.to, &|_| total / ends.to.len() as f64);
            }
        };
        for (source, ends) in self.setup.sources.iter().zip(&self.sources) {
            both(ends, source.pin_ohms, 0.0);
        }
        for ((load, ends), &amps) in self.setup.loads.iter().zip(&self.loads).zip(amps) {
            both(ends, load.pin_ohms.unwrap_or(0.0), amps);
        }
        out
    }
}

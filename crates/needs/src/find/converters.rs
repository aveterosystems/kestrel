//! What belongs around a switching converter: its coil, its bootstrap capacitor, its snubber and its feedback.

use ecad_model::NetId;

use super::{Finder, Near, stages::Stage};
use crate::circuit::{At, Sort};
use crate::rules_used::{CONTROLLER_PARTS, CONVERTER_PARTS, HOT_LOOP};
use crate::{Ask, Kind, Sure};

const FEEDBACK_PINS: &[&str] = &["FB", "VFB", "ADJ", "VADJ", "FBX", "VSENSE", "FEEDBACK"];

impl Finder<'_> {
    pub(super) fn converters(&mut self) {
        for stage in self.stages.iter().filter(|s| s.kind.has_coil()) {
            self.coil(stage);
            self.bootstraps(stage);
            self.snubbers(stage);
        }
        self.feedback();
    }

    fn coil(&mut self, stage: &Stage) {
        let (Some(coil), Some(to)) = (stage.coil, self.switch_pin(stage, stage.switching[0])) else {
            return;
        };
        self.near(Near {
            kind: Kind::Inductor,
            part: coil,
            to,
            limit: None,
            weight: 0.8,
            why: format!(
                "is the inductor of the {} {}",
                stage.kind.text(),
                self.circuit.name(stage.chip)
            ),
            sure: Sure::Certain,
            rule: Some(&CONVERTER_PARTS),
        });
        let parts = vec![self.circuit.id(stage.chip), self.circuit.id(coil)];
        let reason = format!(
            "The current of {} is switched between these parts.",
            self.circuit.name(stage.chip)
        );
        self.found(
            Kind::HotLoop,
            Ask::SameSide { parts },
            reason,
            Sure::Likely,
            Some(&HOT_LOOP),
        );
    }

    /// The pin that drives a switch node: of the chip, or of a transistor when the chip only controls it.
    pub(super) fn switch_pin(&self, stage: &Stage, net: NetId) -> Option<At> {
        let transistor = || self.circuit.of_sort(net, Sort::Transistor).next();
        self.circuit.pin_on(stage.chip, net).or_else(transistor)
    }

    /// Capacitors from the switch node to a pin of the same chip.
    fn bootstraps(&mut self, stage: &Stage) {
        for &net in &stage.switching {
            let on_node = self.circuit.of_sort(net, Sort::Capacitor).map(|at| at.0);
            let found = on_node.filter_map(|c| {
                let far = self.circuit.across(c, net)?;
                let is_apart = !self.circuit.is_ground(far) && !stage.switching.contains(&far);
                let to = self.circuit.pin_on(stage.chip, far).filter(|_| is_apart)?;
                Some((c, to))
            });
            for (part, to) in found.collect::<Vec<_>>() {
                self.near(Near {
                    kind: Kind::Bootstrap,
                    part,
                    to,
                    limit: None,
                    weight: 0.7,
                    why: format!("feeds the upper switch of {}", self.circuit.name(stage.chip)),
                    sure: Sure::Certain,
                    rule: Some(&CONVERTER_PARTS),
                });
            }
        }
    }

    /// A resistor and a capacitor in a row from the switch node to ground, or the capacitor alone.
    fn snubbers(&mut self, stage: &Stage) {
        for &net in &stage.switching {
            let is_small = |part: usize| self.circuit.part(part).amount.is_some_and(|farads| farads <= 1e-8);
            let first = self.circuit.on(net).map(|at| at.0).filter(|&p| self.is_free(p));
            let mut parts: Vec<usize> = vec![];
            for part in first.filter(|&p| matches!(self.circuit.sort(p), Sort::Resistor | Sort::Capacitor)) {
                let Some(far) = self.circuit.across(part, net) else {
                    continue;
                };
                if self.circuit.is_ground(far) {
                    parts.extend(Some(part).filter(|&p| self.circuit.sort(p) == Sort::Capacitor && is_small(p)));
                    continue;
                }
                let rest: Vec<usize> = self.circuit.on(far).map(|at| at.0).filter(|&p| p != part).collect();
                if let [next] = rest[..]
                    && self
                        .circuit
                        .across(next, far)
                        .is_some_and(|n| self.circuit.is_ground(n))
                    && self.circuit.sort(next) != self.circuit.sort(part)
                {
                    parts.extend([part, next]);
                }
            }
            let Some(to) = self.switch_pin(stage, net) else {
                continue;
            };
            for part in parts {
                self.near(Near {
                    kind: Kind::Snubber,
                    part,
                    to,
                    limit: None,
                    weight: 0.6,
                    why: format!("damps the switch node of {}", self.circuit.name(stage.chip)),
                    sure: Sure::Likely,
                    rule: Some(&CONVERTER_PARTS),
                });
            }
        }
    }

    /// The divider at a feedback pin, and the capacitor across it. A pin right on the output has none.
    fn feedback(&mut self) {
        let chips = self
            .circuit
            .all(Sort::Chip)
            .flat_map(|c| (0..self.circuit.part(c).pins.len()).map(move |k| (c, k)));
        let senses: Vec<At> = chips
            .filter(|&at| {
                let pin = self.circuit.pin(at);
                pin.says(FEEDBACK_PINS) && !self.supply_nets.contains(&pin.net)
            })
            .collect();
        for to in senses {
            let net = self.circuit.pin(to).net;
            let parts = self.circuit.on(net).map(|at| at.0);
            let parts: Vec<usize> = parts
                .filter(|&p| matches!(self.circuit.sort(p), Sort::Resistor | Sort::Capacitor) && self.is_free(p))
                .collect();
            for part in parts {
                self.near(Near {
                    kind: Kind::Feedback,
                    part,
                    to,
                    limit: None,
                    weight: 0.7,
                    why: format!("is part of the feedback of {}", self.circuit.name(to.0)),
                    sure: Sure::Certain,
                    rule: Some(&CONTROLLER_PARTS),
                });
            }
        }
    }
}

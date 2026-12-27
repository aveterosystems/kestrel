//! A resistor in series with a capacitor of a supply, which adds to the resistance that the capacitor has itself.
//!
//! A regulator that switches by the ripple of its output needs that, and an input filter is damped with it. The
//! capacitor still belongs where one without a resistor does: Texas Instruments LM5166 data sheet (SNVSA67B), page 19
//! for the resistor, and page 45 for the capacitor at the output side of the inductor and the ground of the chip.

use ecad_model::NetId;

use super::{Finder, Near};
use crate::circuit::Sort;
use crate::{Kind, Sure};

impl Finder<'_> {
    /// The resistor between a capacitor to ground and a supply, and that supply. Nothing else is on the net between them.
    pub(super) fn damper(&self, capacitor: usize, net: NetId) -> Option<(usize, NetId)> {
        let mut others = self.circuit.on(net).map(|at| at.0).filter(|part| *part != capacitor);
        let (resistor, None) = (others.next()?, others.next()) else {
            return None;
        };
        let supply = self.circuit.across(resistor, net)?;
        let is_damper =
            self.circuit.sort(resistor) == Sort::Resistor && self.is_free(resistor) && self.is_supply(supply);
        is_damper.then_some((resistor, supply))
    }

    /// The resistor goes right beside its capacitor.
    pub(super) fn at_damped(&mut self, resistor: usize, capacitor: usize, net: NetId) {
        let Some(to) = self.circuit.pin_on(capacitor, net) else {
            return;
        };
        self.near(Near {
            kind: Kind::Series,
            part: resistor,
            to,
            limit: None,
            weight: 0.6,
            why: format!("is in series with {}", self.circuit.name(capacitor)),
            sure: Sure::Certain,
            rule: None,
        });
    }
}

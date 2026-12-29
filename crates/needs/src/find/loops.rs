//! The hot loop of a converter: from its capacitor through both switches and back, in the order of the current.
//!
//! Which capacitor it is follows Linear Technology AN-139, pages 1 to 5: the one at the input of a buck, the one at the
//! output of a boost, and both of a buck-boost converter.

use ecad_model::NetId;

use super::{
    Finder,
    stages::{Stage, StageKind},
};
use crate::circuit::{At, Sort};
use crate::rules_used::HOT_LOOP;
use crate::{Ask, Kind, Sure};

impl Finder<'_> {
    pub(super) fn loops(&mut self) {
        for (part, stage) in self.at_stage.clone() {
            let stage = &self.stages[stage];
            let Some(net) = self.circuit.above_ground(part) else {
                continue;
            };
            let is_hot = match stage.kind {
                StageKind::Buck => stage.inputs.contains(&net),
                StageKind::Boost => stage.outputs.contains(&net),
                StageKind::BuckBoost => true,
                StageKind::Linear | StageKind::Reference | StageKind::Switch => false,
            };
            let through = if is_hot { self.through(stage, net) } else { None };
            let (Some(through), Some(ends)) = (through, self.ends_of(part, net)) else {
                continue;
            };
            let pads = std::iter::once(ends[0]).chain(through).chain([ends[1]]);
            let pads = pads.map(|at| self.circuit.pin_name(at)).collect();
            let reason = format!(
                "The current of {} is switched in the loop through {}.",
                self.circuit.name(stage.chip),
                self.circuit.name(part)
            );
            self.found(Kind::HotLoop, Ask::Loop { pads }, reason, Sure::Likely, Some(&HOT_LOOP));
        }
    }

    /// The pins of a capacitor: the one on this net, and the one at ground.
    fn ends_of(&self, part: usize, net: NetId) -> Option<[At; 2]> {
        let far = self.circuit.across(part, net)?;
        Some([self.circuit.pin_on(part, net)?, self.circuit.pin_on(part, far)?])
    }

    /// The pins between the hot net and ground: a switch, the switch node, and the switch or diode at the other side.
    fn through(&self, stage: &Stage, hot: NetId) -> Option<Vec<At>> {
        // The half of a buck-boost converter whose switch node is at this side does not matter for a chip with both.
        let node = *stage.switching.first()?;
        let ground = |part: usize| self.ground_of(part);
        let bridge = |part: usize, from: NetId, to: NetId| {
            Some([self.circuit.pin_on(part, from)?, self.circuit.pin_on(part, to)?])
        };
        let joins = |sort: Sort, from: NetId| self.circuit.of_sort(node, sort).find_map(|at| bridge(at.0, from, node));
        let upper = joins(Sort::Diode, hot).or_else(|| joins(Sort::Transistor, hot));
        let own = self.circuit.pin_on(stage.chip, hot);
        let on_node = self.circuit.pin_on(stage.chip, node);
        let mut lower = self
            .circuit
            .of_sort(node, Sort::Diode)
            .chain(self.circuit.of_sort(node, Sort::Transistor));
        let lower = lower.find_map(|at| Some([at, ground(at.0)?]));
        Some(match (upper, lower, own, on_node) {
            // Both switches are parts of their own.
            (Some(upper), Some(lower), ..) => upper.into_iter().chain(lower).collect(),
            (Some(upper), None, _, Some(at)) => vec![upper[0], upper[1], at, ground(stage.chip)?],
            (None, Some(lower), Some(own), Some(at)) => vec![own, at, lower[0], lower[1]],
            (None, None, Some(own), _) => vec![own, ground(stage.chip)?],
            _ => return None,
        })
    }

    /// The ground pin of a part that carries its power.
    fn ground_of(&self, part: usize) -> Option<At> {
        let pins = &self.circuit.part(part).pins;
        let grounds = (0..pins.len()).filter(|&k| self.circuit.is_ground(pins[k].net));
        // An address, enable or sense pin at ground carries none.
        let best = grounds.min_by_key(|&k| match &pins[k] {
            pin if pin.says(&["PGND", "GNDP"]) => 0,
            pin if pin.says(&["GND", "EP", "VSS"]) => 1,
            _ => 2,
        })?;
        Some((part, best))
    }
}

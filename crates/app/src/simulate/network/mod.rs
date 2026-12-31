//! Decoupling: the impedance each load sees into its supply over frequency, against the most the supply may have.
//!
//! - `asking`: working it out for the loads of the supply on show, away from the interface thread
//! - `marks`: the capacitors on the board, by how much each carries at the chosen frequency, and the worst load
//! - `typing`: what the user types of a supply
//!
//! Its sections in the panel are in `simulate::panel::network` and its chart in `simulate::panel::network_chart`.

mod asking;
mod marks;
mod typing;

pub(crate) use asking::is_decoupled_load;
pub(crate) use typing::{Said, said};

use std::sync::Arc;

use ecad_model::NetId;
use ecad_needs::Decoupling;
use ecad_sim::{Copper, Problem, Ripple, decoupling::NetworkResult, decoupling::target};

use crate::simulate::signals::Work;
use crate::workspace::Workspace;

/// The state of decoupling in the Simulate view.
#[derive(Default)]
pub(crate) struct Networks {
    /// `None` until the loads were looked for.
    pub(super) found: Option<Vec<Found>>,
    pub(super) chosen: usize,
    /// Where the pointer is on the chart.
    pub(super) hover: Option<f64>,
    pub(super) step: Option<&'static str>,
    of: Option<Of>,
    /// Goes on until this is let go.
    _work: Option<Work>,
}

/// One load of the supply.
pub(super) struct Found {
    pub decoupling: Decoupling,
    /// `None` until it is worked out.
    pub answer: Option<Result<Answer, Vec<Problem>>>,
}

pub(super) struct Answer {
    pub result: Arc<NetworkResult>,
    pub seconds: f64,
}

/// What the loads were worked out for.
struct Of {
    revision: u64,
    net: NetId,
    copper: Copper,
}

/// Where a load's impedance is furthest over the target, or nearest to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Worst {
    pub hertz: f64,
    pub ohms: f64,
    /// Over the target as a share: above 1 is too much.
    pub over: f64,
    /// The band in which it is over, if it is.
    pub band: Option<[f64; 2]>,
}

impl Networks {
    /// Drops everything that was worked out, as the board was edited.
    pub(super) fn are_old(&mut self) {
        *self = Self {
            chosen: self.chosen,
            hover: self.hover,
            ..Self::default()
        };
    }

    pub(super) fn chosen(&self) -> Option<&Found> {
        self.found.as_ref()?.get(self.chosen)
    }

    /// What is in the way of the load on show.
    pub(super) fn problems(&self) -> &[Problem] {
        match self.chosen().and_then(|found| found.answer.as_ref()) {
            Some(Err(problems)) => problems,
            _ => &[],
        }
    }
}

impl Found {
    pub(super) fn result(&self) -> Option<&Arc<NetworkResult>> {
        Some(&self.answer.as_ref()?.as_ref().ok()?.result)
    }

    pub(super) fn part(&self) -> usize {
        self.decoupling.network.load.part
    }
}

impl Workspace {
    /// What the user said of a supply, or the usual figures.
    pub(super) fn ripple_of(&self, net: NetId) -> Ripple {
        self.simulation.setup.ripple_of(&self.full_net_name(net))
    }

    /// The supply's voltage: as typed here, or else as the power setup or the net's name says.
    pub(super) fn supply_volts(&self, net: NetId) -> Option<f64> {
        self.ripple_of(net).volts.or_else(|| self.known_volts(net))
    }

    /// The supply's voltage as the power setup or the net's name says.
    pub(super) fn known_volts(&self, net: NetId) -> Option<f64> {
        let rail = self.simulation.rails.iter().find(|r| r.net == net);
        self.supply_of(net).map(|s| s.volts).or(rail.and_then(|r| r.volts))
    }

    /// The step in current: the one typed, or else from nothing to all that the loads of the supply draw. The second
    /// says whether it is the latter.
    pub(super) fn step_of(&self, net: NetId) -> Option<(f64, bool)> {
        self.simulation
            .setup
            .step_of(&self.full_net_name(net), self.supply_volts(net))
    }

    /// The most impedance the supply may have, once its voltage and step are known.
    pub(super) fn supply_target(&self, net: NetId) -> Option<f64> {
        let (step, _) = self.step_of(net)?;
        Some(target(self.supply_volts(net)?, self.ripple_of(net).share(), step))
    }

    /// What has to be typed before the supply has a target, or nothing once it has one.
    pub(super) fn target_missing(&self, net: NetId) -> Option<&'static str> {
        match (self.supply_volts(net).is_some(), self.step_of(net).is_some()) {
            (true, true) => None,
            (false, false) => Some("Type the supply voltage and step."),
            (false, true) => Some("Type the supply voltage."),
            (true, false) => Some("Type the step."),
        }
    }

    /// Where a load is worst against the target, up to the highest frequency the target holds to.
    pub(super) fn worst_of(&self, net: NetId, result: &NetworkResult) -> Option<Worst> {
        let target = self.supply_target(net)?;
        let (hertz, ohms) = self.peak_of(net, result)?;
        let up_to = self.judged_to(net, result);
        let curve = &result.curve;
        let within = curve.hertz.iter().zip(&curve.ohms).filter(|(f, _)| **f <= up_to);
        let over: Vec<f64> = within.filter(|(_, z)| **z > target).map(|(f, _)| *f).collect();
        Some(Worst {
            hertz,
            ohms,
            over: ohms / target,
            band: over.first().zip(over.last()).map(|(a, b)| [*a, *b]),
        })
    }

    /// The highest impedance up to where it is judged, and its frequency.
    pub(super) fn peak_of(&self, net: NetId, result: &NetworkResult) -> Option<(f64, f64)> {
        let up_to = self.judged_to(net, result);
        let curve = &result.curve;
        let within = curve.hertz.iter().zip(&curve.ohms).filter(|(f, _)| **f <= up_to);
        within.max_by(|a, b| a.1.total_cmp(b.1)).map(|(f, z)| (*f, *z))
    }

    /// Up to where the target holds: as typed, or where the load's own pins and vias reach it.
    pub(super) fn up_to(&self, net: NetId, result: &NetworkResult) -> f64 {
        self.ripple_of(net).up_to(self.supply_target(net), result.shared)
    }

    /// Up to where the target holds and the planes are worked out.
    fn judged_to(&self, net: NetId, result: &NetworkResult) -> f64 {
        self.up_to(net, result)
            .min(result.trusted_below.unwrap_or(f64::INFINITY))
    }

    /// The frequency the board shows: where the pointer is on the chart, or else the worst point of the load on show
    /// where it is judged. Without a target there is none: shares at an unjudged resonance read like a fault.
    pub(super) fn network_hertz(&self) -> Option<f64> {
        let networks = &self.simulation.network;
        if let Some(hover) = networks.hover {
            return Some(hover);
        }
        let net = self.simulation.net?;
        self.supply_target(net)?;
        Some(self.peak_of(net, networks.chosen()?.result()?)?.0)
    }
}

/// Such as "165 mΩ" or "1.2 Ω".
pub(crate) fn ohms_text(ohms: f64) -> String {
    match ohms {
        v if v >= 1. => format!("{}\u{a0}Ω", three(v)),
        v => format!("{}\u{a0}mΩ", three(v * 1e3)),
    }
}

/// Such as "34 MHz" or "120 kHz".
pub(crate) fn hertz_text(hertz: f64) -> String {
    match hertz {
        v if v >= 1e9 => format!("{}\u{a0}GHz", three(v / 1e9)),
        v if v >= 1e6 => format!("{}\u{a0}MHz", three(v / 1e6)),
        v => format!("{}\u{a0}kHz", three(v / 1e3)),
    }
}

/// Two or three figures that count.
fn three(v: f64) -> String {
    let text = match v.abs() {
        a if a >= 100. => return format!("{v:.0}"),
        a if a >= 10. => format!("{v:.1}"),
        _ => format!("{v:.2}"),
    };
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests;

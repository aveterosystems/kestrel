//! What a supply's voltage may ripple by, and what keeps it, for the impedance of its decoupling.

use serde::{Deserialize, Serialize};

use crate::decoupling::HIGHEST;

/// The share a supply may ripple by until the user says: the AC share of a ±3 % rail in AMD's *Versal PCB Design
/// Guide* (UG863), Target Impedance, which leaves 1 % to the regulator.
pub const USUAL_RIPPLE: f64 = 0.02;
/// A regulator of one phase, as Intel's PDN Tool 2.0 User Guide (683293) takes it: 1 mΩ and 20 nH.
pub const USUAL_REGULATOR: [f64; 2] = [1e-3, 20e-9];

/// What the user says of one supply. What is missing takes the usual figure.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ripple {
    pub net: String,
    /// Its voltage, where the power setup doesn't give it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volts: Option<f64>,
    /// The share of its voltage it may move by, such as 0.05.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
    /// By how many amperes the current of its loads steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Hertz up to which the target holds. Until the user says, see `up_to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<f64>,
    /// The regulator's resistance and inductance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ohms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub henries: Option<f64>,
}

impl Ripple {
    pub fn share(&self) -> f64 {
        self.share.unwrap_or(USUAL_RIPPLE)
    }

    /// Hertz up to which the target holds: as said, or else where the inductance in front of every capacitor, the
    /// load's own pins and vias, reaches the target by itself. Above that no capacitor on the board can help, which
    /// AMD's UG863 and Intel's PDN Tool 2.0 guide (683293, FEFFECTIVE) leave to the package and die.
    pub fn up_to(&self, target: Option<f64>, shared: f64) -> f64 {
        let reachable = target.map_or(HIGHEST, |t| t / (std::f64::consts::TAU * shared));
        self.up_to.unwrap_or(reachable).min(HIGHEST)
    }

    /// Ohms and henries of its regulator.
    pub fn regulator(&self) -> [f64; 2] {
        [
            self.ohms.unwrap_or(USUAL_REGULATOR[0]),
            self.henries.unwrap_or(USUAL_REGULATOR[1]),
        ]
    }
}

impl super::Setup {
    /// What the user said of a supply, or the usual figures.
    pub fn ripple_of(&self, net: &str) -> Ripple {
        let said = self.ripples.iter().find(|r| r.net == net);
        said.cloned().unwrap_or(Ripple {
            net: net.to_owned(),
            ..Ripple::default()
        })
    }

    /// The supply's voltage: as said for its decoupling, or else as fed in the power setup.
    pub fn supply_volts(&self, net: &str) -> Option<f64> {
        let fed = self.sources.iter().find(|s| s.from.net == net).map(|s| s.volts);
        self.ripple_of(net).volts.or(fed)
    }

    /// The step in current: the one said, or else from nothing to all that the supply's loads draw at `volts`. The
    /// second says whether it is the latter.
    pub fn step_of(&self, net: &str, volts: Option<f64>) -> Option<(f64, bool)> {
        if let Some(step) = self.ripple_of(net).step {
            return Some((step, false));
        }
        let volts = volts.unwrap_or(0.).abs();
        let amps = |draws: super::Demand| match draws {
            super::Demand::Amps(a) => a,
            super::Demand::Watts(w) if volts > 0. => w / volts,
            super::Demand::Watts(_) => 0.,
        };
        let all: f64 = self
            .loads
            .iter()
            .filter(|l| l.from.net == net)
            .map(|l| amps(l.draws))
            .sum();
        (all > 0.).then_some((all, true))
    }
}

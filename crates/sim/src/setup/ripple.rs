//! What a supply's voltage may ripple by, and what keeps it, for the impedance of its decoupling.

use serde::{Deserialize, Serialize};

/// The share a supply may ripple by until the user says. No standard sets it, so this is our own choice.
pub const USUAL_RIPPLE: f64 = 0.05;
/// The target holds up to here until the user says. Above it the chip's own package and die decide, which a board
/// doesn't show. Our own choice too.
pub const USUAL_UP_TO: f64 = 100e6;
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
    /// Hertz up to which the target holds.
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

    pub fn up_to(&self) -> f64 {
        self.up_to.unwrap_or(USUAL_UP_TO)
    }

    /// Ohms and henries of its regulator.
    pub fn regulator(&self) -> [f64; 2] {
        [
            self.ohms.unwrap_or(USUAL_REGULATOR[0]),
            self.henries.unwrap_or(USUAL_REGULATOR[1]),
        ]
    }
}

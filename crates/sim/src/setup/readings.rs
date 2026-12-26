//! Temperatures measured on the real board.

use ecad_model::Point;
use serde::{Deserialize, Serialize};

/// One temperature measured on the board when it was as warm as it gets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub of: Measured,
    pub celsius: f64,
    /// What was worked out for the board as it was when it was measured. With it, the power, the air and the board may
    /// change and the reading still counts. Without it, the board was measured just as this setup has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<Expected>,
}

/// What was measured.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Measured {
    /// Inside a part, as its own sensor or a diode tells.
    Chip(String),
    /// The top of a part, at its middle.
    Top(String),
    /// The board under the pads of a part, on average.
    Board(String),
    /// A place on a copper layer, or on the laminate beside it.
    Spot {
        layer: String,
        #[serde(with = "super::ends::one")]
        at: Point,
    },
}

/// A temperature that was worked out, and how much hangs on what nobody knows of the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    pub ambient_c: f64,
    pub celsius: f64,
    /// The share by which the rise may be off for each thing that is not known, the last of them for the part itself.
    pub shares: [f64; 6],
}

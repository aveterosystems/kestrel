//! Heatsinks on top of parts.

use serde::{Deserialize, Serialize};

/// A heatsink on the top of a part, in the middle. It counts once it is described in full.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heatsink {
    pub part: String,
    /// K·cm²/W of the pad, tape or paste between the two, from its data sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<f64>,
    #[serde(flatten)]
    pub kind: SinkKind,
}

/// How a heatsink is described.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SinkKind {
    Plates(PlateFins),
    /// By the maker's figure.
    Rated(RatedSink),
}

/// Straight fins side by side on a flat base, all of aluminium. Lengths are in millimetres, and zero while not given.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlateFins {
    /// Along the fins.
    pub length: f64,
    /// Across them.
    pub width: f64,
    /// With the base.
    pub height: f64,
    pub base: f64,
    pub fins: u32,
    pub fin_thickness: f64,
    pub run: FinRun,
    /// 0 to 1, of the bare or treated metal.
    pub emissivity: f64,
}

/// Which way fins run on the board as it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FinRun {
    #[default]
    UpDown,
    Across,
}

/// A heatsink of any shape, by its maker's figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RatedSink {
    /// K/W from the sink to the air, zero while not given.
    pub to_air: f64,
    /// Kelvin above the air at which that holds, in still air.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_rise: Option<f64>,
}

impl PlateFins {
    /// What aluminium radiates, bare and black anodised, as measured by Zhang (thesis, Simon Fraser University, etd20527,
    /// page 54).
    pub const BARE: f64 = 0.03;
    pub const BLACK: f64 = 0.89;

    /// Millimetres between two fins.
    pub fn gap(&self) -> f64 {
        (self.width - f64::from(self.fins) * self.fin_thickness) / (f64::from(self.fins) - 1.0)
    }
}

impl Default for PlateFins {
    fn default() -> Self {
        Self {
            length: 0.0,
            width: 0.0,
            height: 0.0,
            base: 0.0,
            fins: 0,
            fin_thickness: 0.0,
            run: FinRun::default(),
            emissivity: Self::BARE,
        }
    }
}

impl Heatsink {
    /// Whether everything is given that its heat depends on.
    pub fn is_complete(&self) -> bool {
        let known = match &self.kind {
            SinkKind::Plates(p) => {
                p.fins >= 2
                    && [p.length, p.width, p.height, p.base, p.fin_thickness]
                        .iter()
                        .all(|v| *v > 0.0)
            }
            SinkKind::Rated(r) => r.to_air > 0.0,
        };
        known && self.pad.is_some()
    }
}

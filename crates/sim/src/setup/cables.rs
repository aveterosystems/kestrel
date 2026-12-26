//! What leaves the board by wire.

use serde::{Deserialize, Serialize};

/// The cable of a connector, a terminal or a bolt: one wire at each pin. It carries heat off the board, and warms
/// itself by its own current.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cable {
    pub part: String,
    /// Numbers of the pads with a wire. Empty means every one but those that only hold the part (MP). Pads with
    /// the same number share a wire.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<String>,
    /// Copper of each wire, in square millimetres.
    pub mm2: f64,
    /// Without insulation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bare: bool,
    /// The size is a guess, so temperatures are less sure.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guessed: bool,
    /// What each wire carries, for pins that no source or load of the setup is on. Without it they carry nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amps: Option<f64>,
}

/// The copper of a wire by its American gauge, in square millimetres. 1/0 is 0, 2/0 is -1 and so on (ASTM B258).
pub fn gauge_mm2(gauge: f64) -> f64 {
    let millimetres = 0.127 * 92f64.powf((36.0 - gauge) / 39.0);
    std::f64::consts::PI / 4.0 * millimetres * millimetres
}

/// The American gauge of a wire, which is seldom a whole one for a metric size.
pub fn mm2_gauge(mm2: f64) -> f64 {
    let millimetres = (4.0 / std::f64::consts::PI * mm2).sqrt();
    36.0 - 39.0 * (millimetres / 0.127).ln() / 92f64.ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ASTM B258: 0.0100 inch for 30, 0.1019 for 10 and 0.4600 for 4/0.
    #[test]
    fn gauges_are_those_of_the_standard() {
        for (gauge, inch) in [(30.0, 0.0100), (10.0, 0.1019), (-3.0, 0.46)] {
            let mm2 = std::f64::consts::PI / 4.0 * f64::powi(inch * 25.4, 2);
            assert!((gauge_mm2(gauge) / mm2 - 1.0).abs() < 6e-3, "{gauge}");
            assert!((mm2_gauge(gauge_mm2(gauge)) - gauge).abs() < 1e-9);
        }
    }
}

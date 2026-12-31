//! The radiated limits that a product is tested against, from 30 MHz to 1 GHz.
//!
//! - CISPR 32:2015 (EN 55032), Annex A, the tables of radiated limits below 1 GHz: quasi-peak, at 10 m or at 3 m.
//! - FCC 47 CFR §15.109(a) and (b): quasi-peak, Class B at 3 m and Class A at 10 m. §15.31(f)(1) lets them be measured
//!   at another distance and scaled by the inverse of it.
//!
//! Where two bands meet, the lower limit holds, as both say.

use serde::{Deserialize, Serialize};

/// The lowest and highest frequency the limits here cover.
pub const LOWEST: f64 = 30e6;
pub const HIGHEST: f64 = 1e9;

/// Which rules a product is tested by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standard {
    /// CISPR 32 and EN 55032, for Europe and most of the world.
    #[default]
    Cispr32,
    /// FCC Part 15, for the United States.
    Fcc15,
}

/// Class A for business and industry, Class B for the home, which is stricter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    A,
    #[default]
    B,
}

/// A limit line: the standard, its class and the distance it is measured at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub standard: Standard,
    pub class: Class,
    /// 3 or 10.
    pub metres: f64,
}

/// Bands of a limit: the highest frequency of each and its level in dBµV/m.
type Bands = &'static [(f64, f64)];

const CISPR_A_10: Bands = &[(230e6, 40.0), (1e9, 47.0)];
const CISPR_B_10: Bands = &[(230e6, 30.0), (1e9, 37.0)];
const CISPR_A_3: Bands = &[(230e6, 50.0), (1e9, 57.0)];
const CISPR_B_3: Bands = &[(230e6, 40.0), (1e9, 47.0)];
/// In µV/m, as the rule gives them: 90, 150, 210 and 300 at 10 m.
const FCC_A_10: Bands = &[(88e6, 39.08), (216e6, 43.52), (960e6, 46.44), (1e9, 49.54)];
/// 100, 150, 200 and 500 µV/m at 3 m.
const FCC_B_3: Bands = &[(88e6, 40.0), (216e6, 43.52), (960e6, 46.02), (1e9, 53.98)];

impl Limit {
    /// The limit in dBµV/m at a frequency, or `None` outside 30 MHz to 1 GHz.
    pub fn at(&self, hertz: f64) -> Option<f64> {
        if !(LOWEST..=HIGHEST).contains(&hertz) {
            return None;
        }
        let (bands, measured_at) = self.bands();
        let level = bands.iter().find(|(top, _)| hertz <= *top)?.1;
        Some(level + 20.0 * (measured_at / self.metres).log10())
    }

    /// The table for this class, and the distance it is given for.
    fn bands(&self) -> (Bands, f64) {
        let near = self.metres < 6.5;
        match (self.standard, self.class) {
            (Standard::Cispr32, Class::A) if near => (CISPR_A_3, 3.0),
            (Standard::Cispr32, Class::A) => (CISPR_A_10, 10.0),
            (Standard::Cispr32, Class::B) if near => (CISPR_B_3, 3.0),
            (Standard::Cispr32, Class::B) => (CISPR_B_10, 10.0),
            (Standard::Fcc15, Class::A) => (FCC_A_10, 10.0),
            (Standard::Fcc15, Class::B) => (FCC_B_3, 3.0),
        }
    }
}

/// Volts a metre in dBµV/m.
pub fn decibels(volts: f64) -> f64 {
    20.0 * (volts * 1e6).log10()
}

//! What a mouse wheel and two fingers on a trackpad do to a drawing.

use serde::{Deserialize, Serialize};

/// What turning a wheel or moving two fingers does. With Ctrl or ⌘ held, either zooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Scrolling {
    Zooms,
    Moves,
}

/// How the wheel and the trackpad work the drawings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Pointing {
    pub wheel: Scrolling,
    pub trackpad: Scrolling,
    /// Turning the wheel up zooms out.
    pub reversed: bool,
    /// How fast it zooms, from 0 to 1. Half way is as fast as it was made.
    pub speed: f32,
}

impl Default for Pointing {
    fn default() -> Self {
        Self {
            wheel: Scrolling::Zooms,
            trackpad: Scrolling::Moves,
            reversed: false,
            speed: 0.5,
        }
    }
}

impl Pointing {
    /// By how much to zoom when the usual would be by `e` to the power of `by`. The slowest is a quarter as fast as
    /// the usual, and the fastest four times.
    pub(crate) fn zoom(self, by: f64) -> f64 {
        // A file edited by hand may say anything.
        let speed = if self.speed.is_finite() {
            self.speed.clamp(0., 1.)
        } else {
            0.5
        };
        let way = if self.reversed { -1. } else { 1. };
        (by * way * 4_f64.powf(f64::from(speed) * 2. - 1.)).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_way_zooms_as_it_always_did() {
        assert!((Pointing::default().zoom(0.3) - 0.3_f64.exp()).abs() < 1e-12);
    }

    #[test]
    fn the_ends_are_four_times_apart_from_the_middle_and_reversed_undoes_it() {
        let at = |speed, reversed| {
            let pointing = Pointing {
                speed,
                reversed,
                ..Default::default()
            };
            pointing.zoom(0.3).ln()
        };
        assert!((at(1., false) - 1.2).abs() < 1e-9);
        assert!((at(0., false) - 0.075).abs() < 1e-9);
        assert!((at(0.5, true) + 0.3).abs() < 1e-9);
        assert!((at(f32::NAN, false) - 0.3).abs() < 1e-9);
        assert!((at(40., false) - 1.2).abs() < 1e-9);
    }
}

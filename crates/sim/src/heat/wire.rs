//! One wire as a long fin: how much heat it takes from its end, and how warm its own current makes it far from there.
//!
//! Along the wire the heat balance is k A T'' = shed(T) - made(T), in watts per metre. For a long wire that can be
//! summed once whatever the film does with temperature: the heat into its end is √(2 k A ∫(shed - made) dT), from its
//! temperature far away to that of its end. With an even film and no current this is √(h P k A) for each kelvin, the
//! infinite fin of Incropera and DeWitt, table 3.4.

use std::f64::consts::PI;

use super::COPPER;
use super::air::{PRANDTL, mean, radiated};
use crate::setup::{Air, Cable, Copper};

/// W/mK of PVC (Lienhard, A Heat Transfer Textbook, version 6.00, table A.2).
const PVC: f64 = 0.16;
/// What shines from insulation and from bare, dull copper (the same, table 10.1: rubber 0.86 to 0.94, black gloss 0.90
/// and copper 0.12 to 0.15).
const SHINE: [f64; 2] = [0.9, 0.13];
/// How much wider a bundle of strands is than one solid wire of the same copper, from the diameters of H07V-K.
const STRANDED: f64 = 1.15;
/// Millimetres of insulation up to a size in square millimetres: H05V-K and H07V-K to EN 50525-2-31, from the data
/// sheet of Kabelwerk Eupen.
///
/// shortcut: other insulation is thinner on small wires. Ask for it when somebody has measured such a wire.
const WALLS: [(f64, f64); 10] = [
    (1.0, 0.6),
    (1.5, 0.7),
    (6.0, 0.8),
    (16.0, 1.0),
    (35.0, 1.2),
    (70.0, 1.4),
    (120.0, 1.6),
    (150.0, 1.8),
    (185.0, 2.0),
    (f64::INFINITY, 2.2),
];
/// Kelvin above the air at which a wire is taken to have no temperature to settle at.
const HOTTEST: f64 = 1000.0;

/// A wire with its insulation, in still air whatever moves over the board.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Wire {
    /// Square metres of copper.
    copper: f64,
    /// Metres across, with the insulation.
    across: f64,
    /// Kelvin metres per watt through the insulation.
    insulated: f64,
    shine: f64,
}

impl Wire {
    pub(super) fn new(cable: &Cable) -> Self {
        let bare = STRANDED * (4.0 / PI * cable.mm2).sqrt();
        let wall = WALLS.iter().find(|w| cable.mm2 <= w.0).map_or(0.0, |w| w.1);
        let across = if cable.bare { bare } else { bare + 2.0 * wall };
        Self {
            copper: cable.mm2 * 1e-6,
            across: across * 1e-3,
            insulated: (across / bare).ln() / (2.0 * PI * PVC),
            shine: SHINE[cable.bare as usize],
        }
    }

    /// Kelvin above the air that its own current keeps it at, far from its end. `None` when it cannot shed that much.
    pub(super) fn far(&self, air: &Air, amps: f64) -> Option<f64> {
        if amps == 0.0 {
            return Some(0.0);
        }
        let (mut low, mut high) = (0.0, HOTTEST);
        if self.balance(air, amps, high) <= 0.0 {
            return None;
        }
        for _ in 0..50 {
            let middle = (low + high) / 2.0;
            if self.balance(air, amps, middle) > 0.0 {
                high = middle;
            } else {
                low = middle;
            }
        }
        Some(high)
    }

    /// W/K into the wire, for each kelvin that its end is warmer than its `far` part.
    pub(super) fn takes(&self, air: &Air, amps: f64, far: f64, end: f64) -> f64 {
        const STEPS: usize = 16;
        // The share stays the same down to no difference at all, but could not be told there.
        let apart = if (end - far).abs() < 0.1 { 0.1 } else { end - far };
        let sum: f64 = (0..STEPS)
            .map(|i| (i as f64 + 0.5) / STEPS as f64)
            .map(|part| self.balance(air, amps, far + part * apart) / apart)
            .sum();
        (2.0 * COPPER * self.copper * sum.max(0.0) / STEPS as f64).sqrt()
    }

    /// Watts that a metre sheds at a rise over the air, less those its current makes there.
    fn balance(&self, air: &Air, amps: f64, rise: f64) -> f64 {
        // The wire's own copper, whatever was measured of the board's.
        let ohms = Copper::default().resistivity_at(air.ambient_c + rise) / self.copper;
        let mut surface = rise;
        let mut film = 0.0;
        // Each turn takes the error down fiftyfold, as the insulation resists far less than the air.
        for _ in 0..5 {
            film = self.film(air, surface) * PI * self.across;
            surface = rise / (1.0 + film * self.insulated);
        }
        film * surface - amps * amps * ohms
    }

    /// W/m²K off its surface. Air: Churchill and Chu, 1975, for a long level cylinder (Incropera and DeWitt 9.34,
    /// Lienhard 8.29). A film that is given for the board holds here as well, with the radiation in it.
    fn film(&self, air: &Air, surface: f64) -> f64 {
        if let Some([top, bottom]) = air.film {
            return (top + bottom) / 2.0;
        }
        let m = mean(air, surface);
        let spread = (1.0f64 + (0.559 / PRANDTL).powf(9.0 / 16.0)).powf(8.0 / 27.0);
        let nusselt = 0.60 + 0.387 * (m.lift * self.across.powi(3)).powf(1.0 / 6.0) / spread;
        let shining = Air {
            emissivity: self.shine,
            ..air.clone()
        };
        nusselt.powi(2) * m.conduct / self.across + radiated(&shining, air.ambient_c + surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(mm2: f64) -> Wire {
        Wire::new(&Cable {
            mm2,
            ..Default::default()
        })
    }

    /// The diameters in the data sheet of Kabelwerk Eupen, edition 10/2017.
    #[test]
    fn wires_are_as_thick_as_real_ones() {
        for (mm2, across) in [
            (0.5, 2.1),
            (1.5, 2.9),
            (4.0, 4.1),
            (10.0, 6.1),
            (25.0, 8.9),
            (95.0, 15.6),
            (240.0, 24.6),
        ] {
            let ours = wire(mm2).across * 1e3;
            assert!((ours / across - 1.0).abs() < 0.04, "{mm2} mm²: {ours}, not {across}");
        }
    }

    /// Lienhard, example 8.4, on the ground: a line 5 mm across, 100 K above air of 27 °C. Nu = (0.6 + 0.926)², and
    /// its air carries 0.0297 W/mK.
    #[test]
    fn a_line_cools_like_the_one_in_the_textbook() {
        let air = Air {
            ambient_c: 27.0,
            ..Air::default()
        };
        let line = Wire {
            across: 5e-3,
            ..Wire::default()
        };
        let film = line.film(&air, 100.0);
        assert!((film / 13.83 - 1.0).abs() < 0.02, "{film} W/m²K");
    }

    /// A share of 0.35 in `doubt.rs` stands for one size up or down.
    #[test]
    fn the_next_size_moves_the_heat_by_a_third() {
        let air = Air::default();
        for sizes in [16.0, 25.0, 35.0, 50.0, 70.0].windows(2) {
            let [thin, thick] = [sizes[0], sizes[1]].map(|mm2| {
                let far = wire(mm2).far(&air, 40.0).unwrap();
                let takes = wire(mm2).takes(&air, 40.0, far, 60.0);
                (takes, takes * far)
            });
            assert!((thick.0 / thin.0 - 1.0) < 0.45, "{thin:?} {thick:?}");
            assert!((thin.1 / thick.1 - 1.0) < 0.45, "{thin:?} {thick:?}");
        }
    }

    #[test]
    fn a_wire_far_too_thin_has_no_temperature() {
        assert_eq!(wire(0.05).far(&Air::default(), 200.0), None);
        assert_eq!(wire(0.05).far(&Air::default(), 0.0), Some(0.0));
    }
}

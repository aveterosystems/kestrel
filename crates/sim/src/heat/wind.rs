//! Air that blows along a board from a known side. The front edge cools best, and what one part warms reaches those
//! behind it.
//!
//! The law is that of the flow over a flat plate whose temperature changes along the way: every step in it starts a
//! layer of warm air of its own, and the layers add up (Kays and Crawford, Convective Heat and Mass Transfer, chapters
//! 10 and 13). What one step has given the air by the time it gets further on is the integral of Incropera and DeWitt's
//! 7.41 with 7.23 while the air is smooth, and of 7.42 with 7.37 where `bumps` have stirred it. Nothing here is fitted.
//!
//! shortcut: where it is stirred, the air is taken as if it had been so from the front edge on.

use super::air::{Near, PRANDTL, mean};
use super::patch::Patch;
use crate::setup::Air;

/// How a line of cells cools, by how many cells of board the wind has passed.
pub(super) struct Wind {
    /// While the air is smooth, and where it is stirred.
    ways: [Way; 2],
}

struct Way {
    /// For each cell, what it gives for a kelvin that starts at each cell up to itself.
    gives: Vec<Vec<f64>>,
    /// W/m²K for a cell on its own at the front.
    film: f64,
}

impl Way {
    /// `given` tells how much has been given from one cell to another, counted from the front.
    fn new(most: usize, film: f64, given: impl Fn(f64, f64) -> f64) -> Self {
        let given = |from: usize, to: usize| if from < to { given(from as f64, to as f64) } else { 0.0 };
        let gives = |cell| (0..=cell).map(|i| given(i, cell + 1) - given(i, cell)).collect();
        Self {
            gives: (0..most).map(gives).collect(),
            film,
        }
    }
}

impl Wind {
    /// For lines of up to `most` cells of `side` metres.
    pub(super) fn new(air: &Air, patch: Patch, side: f64, most: usize) -> Self {
        let m = mean(air, patch.rise);
        let reynolds = air.speed * side / m.viscosity;
        let scale = m.conduct / side * PRANDTL.cbrt();
        let smooth = Way::new(most, 0.664 * reynolds.sqrt() * scale, |from, to| {
            to.sqrt() * (1.0 - (from / to).powf(0.75)).powf(2.0 / 3.0)
        });
        let stirred = Way::new(most, 0.037 * reynolds.powf(0.8) * scale, |from, to| {
            (to.powf(0.9) - from.powf(0.9)).powf(8.0 / 9.0)
        });
        Self {
            ways: [smooth, stirred],
        }
    }

    /// What cools each cell of a line, from the kelvin of all of them, the first to meet the wind first. The air is
    /// stirred `from` some cell on.
    pub(super) fn along(&self, warm: &[f64], from: usize) -> Vec<Near> {
        let one = |(cell, &own): (usize, &f64)| {
            let way = &self.ways[usize::from(cell >= from)];
            let gives = &way.gives[cell];
            let steps = (0..=cell).map(|i| warm[i] - if i > 0 { warm[i - 1] } else { 0.0 });
            let lost: f64 = steps.zip(gives).map(|(step, gives)| step * gives).sum();
            // Any film would do, as the kelvin make up for it. A plate that is warm all over has half this one, and a
            // small warm part about all of it, so that the turns of `solving` close in fast on both.
            let film = 2.0 * gives[0];
            Near {
                film: way.film * film,
                kelvin: own - lost / film,
            }
        };
        warm.iter().enumerate().map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// W/m²K × K of a plate 0.2 m long in air of 27 °C at 5 m/s, cell by cell.
    fn lost(warm: impl Fn(f64) -> f64, from: usize) -> Vec<f64> {
        let air = Air {
            ambient_c: 27.0,
            speed: 5.0,
            ..Air::default()
        };
        let patch = Patch {
            rise: 0.0,
            size: 0.05,
            height: 0.2,
            rim: 1.0,
            share: 1.0,
        };
        let warm: Vec<f64> = (0..200).map(|i| warm((f64::from(i) + 0.5) / 200.0)).collect();
        let near = Wind::new(&air, patch, 1e-3, 200).along(&warm, from);
        near.iter().zip(&warm).map(|(n, t)| n.film * (t - n.kelvin)).collect()
    }

    /// The film of a plate at the given share of its length, for Nusselt's number over √Re ∛Pr.
    fn film(factor: f64, share: f64) -> f64 {
        let x = 0.2 * share;
        factor * (5.0 * x / 15.784e-6).sqrt() * PRANDTL.cbrt() * 0.026098 / x
    }

    fn near(got: f64, want: f64) {
        assert!((got / want - 1.0).abs() < 0.01, "{got} W/m², not {want}");
    }

    /// Incropera and DeWitt, 7.23: a plate of one temperature.
    #[test]
    fn an_even_plate_cools_as_in_the_textbook() {
        let got = lost(|_| 1.0, 200);
        near(got[99], film(0.332, 0.4975));
        near(got[199], film(0.332, 0.9975));
    }

    /// The same, 7.37, for a plate over which the air is stirred, and 7.46 for one that gives off even heat there. With
    /// that its film is 4 % more, and it warms with the fifth root of the way.
    #[test]
    fn stirred_air_cools_as_in_the_textbook() {
        let film = |factor: f64, share: f64| {
            let x = 0.2 * share;
            factor * (5.0 * x / 15.784e-6).powf(0.8) * PRANDTL.cbrt() * 0.026098 / x
        };
        let got = lost(|_| 1.0, 100);
        near(
            got[99],
            0.332 / 0.0296 * film(0.0296, 0.4975) * (5.0 * 0.0995 / 15.784e-6f64).powf(-0.3),
        );
        near(got[199], film(0.0296, 0.9975));
        let even = lost(|x| x.powf(0.2), 0);
        near(even[199], film(0.0308, 0.9975));
    }

    /// Incropera and DeWitt, 7.45: a plate that gives off as much heat everywhere has 0.453 in place of 0.332, and warms
    /// with the root of the way.
    #[test]
    fn even_heat_warms_a_plate_as_in_the_textbook() {
        let got = lost(f64::sqrt, 200);
        for cell in [49, 99, 199] {
            let share = (cell as f64 + 0.5) / 200.0;
            near(got[cell], film(0.453, share) * share.sqrt());
        }
    }

    /// The board behind a hot part takes heat from the air.
    #[test]
    fn what_lies_behind_a_hot_part_is_warmed() {
        let got = lost(|x| if (0.3..0.4).contains(&x) { 1.0 } else { 0.0 }, 200);
        assert!(got[..60].iter().all(|&v| v == 0.0));
        assert!(got[80..].iter().all(|&v| v < 0.0));
        let (hot, behind): (f64, f64) = (got[60..80].iter().sum(), got[80..].iter().sum());
        assert!(-behind < hot && -behind > 0.2 * hot, "{hot} and {behind}");
    }
}

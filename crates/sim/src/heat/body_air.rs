//! How a small body that stands on a board loses heat to the air.

use super::air::{Near, PRANDTL, mean};
use super::model::Case;
use crate::setup::Air;

/// What the air does to a part's body at `rise`. `around` is the rise of the board under it, and `board` what cools
/// that.
///
/// The air there is already as warm as the board makes it. So the board's own film takes what a piece of board would
/// lose, and the body's own only what it is warmer than that: superposition, which is what the adiabatic heat
/// transfer coefficient rests on (Moffat and Anderson, 1990).
pub(super) fn carried(air: &Air, case: &Case, rise: f64, around: f64, board: Near) -> Near {
    if air.film.is_some() || rise <= 0.0 {
        return board;
    }
    let around = around.clamp(0.0, rise);
    let share = around / rise;
    let film = board.film * share + own(air, case.size, rise - around) * (1.0 - share);
    Near {
        film,
        kelvin: board.film * board.kelvin / film.max(f64::MIN_POSITIVE),
    }
}

/// The film of a body alone. Still air: Culham, Yovanovich and Lee, IEEE Trans. CPMT-A 18, 1995, for a cuboid with
/// sides alike, on the root of its area. Moving air: Incropera and DeWitt 7.30, blended by 9.64 as on the board.
fn own(air: &Air, size: f64, rise: f64) -> f64 {
    let m = mean(air, rise);
    let still = 3.42 + 0.524 * (m.lift * size.powi(3)).powf(0.25);
    let moving = 0.664 * (air.speed * size / m.viscosity).sqrt() * PRANDTL.cbrt();
    (still.powi(3) + moving.powi(3)).cbrt() * m.conduct / size
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sphere that only conducts gives 2√π on the root of its area, and no shape gives much less. In a fluid that
    /// hardly rises the film has to come down to that.
    #[test]
    fn a_tiny_body_only_conducts() {
        let air = Air::default();
        let size = 1e-4;
        let nusselt = own(&air, size, 1.0) * size / mean(&air, 1.0).conduct;
        assert!(
            (nusselt / (2.0 * std::f64::consts::PI.sqrt()) - 1.0).abs() < 0.06,
            "{nusselt}"
        );
    }

    /// As warm as the board, a body is a piece of board. In cold surroundings it is on its own.
    #[test]
    fn a_body_starts_from_the_air_of_the_board() {
        let (air, case) = (
            Air::default(),
            Case {
                size: 0.01,
                seen: 1.0,
                down: false,
                around: vec![],
            },
        );
        let board = Near {
            film: 8.0,
            kelvin: 12.0,
        };
        assert_eq!(carried(&air, &case, 50.0, 50.0, board), board);
        let lost = |around: f64| {
            let near = carried(&air, &case, 50.0, around, board);
            near.film * (50.0 - near.kelvin)
        };
        // What the piece of board under it would lose, and its own share for each kelvin above that.
        for around in [0.0, 12.0, 30.0] {
            let want = 8.0 * (around - 12.0) + own(&air, 0.01, 50.0 - around) * (50.0 - around);
            assert!((lost(around) - want).abs() < 1e-9, "{around}: {}", lost(around));
        }
    }
}

//! How the faces of a board lose heat.

use crate::setup::{Air, Standing};

const ZERO_C: f64 = 273.15;
/// Stefan and Boltzmann's constant, W/m²K⁴.
const RADIATION: f64 = 5.670_374e-8;

/// W/m²K carried away by air from the top, the bottom and the edges, for a mean surface temperature.
///
/// Still air: Incropera and DeWitt, equations 9.27 (upright), 9.30 and 9.32 (flat). Moving air:
/// 7.30, laminar flow along a plate. The two are blended by cubes, 9.64.
pub(super) fn films(air: &Air, surface: f64, length: f64, face: f64, girth: f64) -> [f64; 3] {
    const PRANDTL: f64 = 0.71;
    let mean = (surface + air.ambient_c) / 2.0;
    let conduct = 0.0241 + 7.4e-5 * mean;
    let viscosity = (13.3 + 0.092 * mean) * 1e-6;
    let rayleigh = |l: f64| {
        let buoyancy = 9.81 / (mean + ZERO_C) * (surface - air.ambient_c).abs().max(1e-3);
        buoyancy * l.powi(3) * PRANDTL / viscosity.powi(2)
    };
    let upright = |l: f64| {
        let spread = (1.0f64 + (0.492 / PRANDTL).powf(9.0 / 16.0)).powf(4.0 / 9.0);
        (0.68 + 0.670 * rayleigh(l).powf(0.25) / spread) * conduct / l
    };
    let still = match air.board {
        Standing::Upright => [upright(length); 3],
        Standing::Flat => {
            let l = face / girth;
            let ra = rayleigh(l);
            let top = if ra < 1e7 {
                0.54 * ra.powf(0.25)
            } else {
                0.15 * ra.powf(1.0 / 3.0)
            };
            let (up, down) = (top * conduct / l, 0.27 * ra.powf(0.25) * conduct / l);
            // A board cooler than the air swaps the two.
            let faces = if surface >= air.ambient_c {
                [up, down]
            } else {
                [down, up]
            };
            [faces[0], faces[1], up]
        }
    };
    let reynolds = air.speed * length / viscosity;
    let moving = 0.664 * reynolds.sqrt() * PRANDTL.cbrt() * conduct / length;
    let mut out = still.map(|s| (s.powi(3) + moving.powi(3)).cbrt());
    if let Some([top, bottom]) = air.film {
        out = [top, bottom, (top + bottom) / 2.0];
    }
    out
}

pub(super) fn radiated(air: &Air, celsius: f64) -> f64 {
    let (t, a) = (celsius + ZERO_C, air.ambient_c + ZERO_C);
    air.emissivity * RADIATION * (t * t + a * a) * (t + a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: f64, want: f64) {
        assert!((got / want - 1.0).abs() < 0.02, "{got} W/m²K, not {want}");
    }

    /// Incropera and DeWitt, example 9.3: a long duct 0.75 m wide and 0.3 m high at 45 °C, in air
    /// at 15 °C.
    #[test]
    fn still_air_cools_like_the_textbook_duct() {
        let mut air = Air {
            ambient_c: 15.0,
            ..Air::default()
        };
        // For a long face, its area over its girth is half its width.
        let [top, bottom, _] = films(&air, 45.0, 0.3, 0.375, 1.0);
        near(top, 5.47);
        near(bottom, 2.07);
        let [cold_top, cold_bottom, _] = films(&air, -15.0, 0.3, 0.375, 1.0);
        assert!(cold_top < cold_bottom);
        air.board = Standing::Upright;
        near(films(&air, 45.0, 0.3, 0.375, 1.0)[0], 4.23);
    }

    /// Half a metre of plate in air of 27 °C at 5 m/s: 0.664 √157 300 ∛0.707 × 0.0263 / 0.5.
    #[test]
    fn moving_air_follows_the_flat_plate() {
        let air = Air {
            ambient_c: 27.0,
            speed: 5.0,
            ..Air::default()
        };
        near(films(&air, 27.0, 0.5, 0.25, 2.0)[0], 12.34);
    }
}

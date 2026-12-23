//! How the faces of a board lose heat.

use crate::setup::{Air, Standing};

const ZERO_C: f64 = 273.15;
/// Stefan and Boltzmann's constant, W/m²K⁴.
const RADIATION: f64 = 5.670_374e-8;

/// W/m²K carried away by air from the top, the bottom and the edges, for a mean surface temperature.
///
/// Still air: Incropera and DeWitt, equations 9.27 (upright), 9.30 and 9.32 (flat). Moving air:
/// 7.30, laminar flow along a plate. The two are blended by cubes, 9.64.
pub(crate) fn films(air: &Air, surface: f64, length: f64, face: f64, girth: f64) -> [f64; 3] {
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

pub(crate) fn radiated(air: &Air, celsius: f64) -> f64 {
    let (t, a) = (celsius + ZERO_C, air.ambient_c + ZERO_C);
    air.emissivity * RADIATION * (t * t + a * a) * (t + a)
}

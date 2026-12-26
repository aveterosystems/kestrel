//! How the faces of a board lose heat.

use super::patch::Patch;
use crate::setup::{Air, Standing};

const ZERO_C: f64 = 273.15;
/// Stefan and Boltzmann's constant, W/m²K⁴.
const RADIATION: f64 = 5.670_374e-8;

/// What cools one place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Near {
    /// W/m²K to the air right over it.
    pub film: f64,
    /// Kelvin by which that air is warmer than the room.
    pub kelvin: f64,
}

/// Still air and moving air at once, from what each of them alone would do. The two are blended by cubes, 9.64, and
/// each takes its part of the cubes. `strength` is the W/m²K of each over the whole face.
pub(super) fn together(near: [Near; 2], strength: [f64; 2]) -> Near {
    let both = blend(strength[0], strength[1]);
    if both <= 0.0 {
        return near[0];
    }
    let films = [0, 1].map(|i| near[i].film * (strength[i] / both).powi(2));
    let film = films[0] + films[1];
    Near {
        film,
        kelvin: (films[0] * near[0].kelvin + films[1] * near[1].kelvin) / film.max(f64::MIN_POSITIVE),
    }
}

/// The film of still air on a face, to the air right over it: `upright` for a board that stands and `flat` for one that
/// lies. It stays over the board and warms up.
pub(super) fn still(air: &Air, patch: Patch) -> f64 {
    match air.board {
        Standing::Upright => upright(air, patch),
        Standing::Flat => flat(air, patch),
    }
}

/// Air at the mean of its own temperature and that of a surface `rise` kelvin above it.
pub(super) struct Mean {
    /// W/mK, and m²/s.
    pub conduct: f64,
    pub viscosity: f64,
    /// Rayleigh's number for a length of one metre.
    pub lift: f64,
}

pub(super) const PRANDTL: f64 = 0.71;

pub(super) fn mean(air: &Air, rise: f64) -> Mean {
    let celsius = air.ambient_c + rise / 2.0;
    let viscosity = (13.3 + 0.092 * celsius) * 1e-6;
    Mean {
        conduct: 0.0241 + 7.4e-5 * celsius,
        viscosity,
        lift: 9.81 / (celsius + ZERO_C) * rise.abs().max(1e-3) * PRANDTL / viscosity.powi(2),
    }
}

/// The film on both faces of a board that stands upright, to the air right over them: Incropera and DeWitt, equation
/// 9.27, for a plate as high as the warm part. That formula counts from the air of the room, so the film to air that
/// has warmed on the way up is larger. The factor is fitted together with those of `warm_air`.
///
/// shortcut: solved for level tracks only. A spot or a track that runs upwards also draws in air from its sides.
/// Solve some in three dimensions when a measured board asks for it.
fn upright(air: &Air, patch: Patch) -> f64 {
    const NEAR: f64 = 1.505;
    NEAR * plate(&mean(air, patch.rise), patch.height)
}

/// The film of still air on an upright plate, counted from the air of the room: Incropera and DeWitt, 9.27.
pub(super) fn plate(m: &Mean, height: f64) -> f64 {
    let spread = (1.0f64 + (0.492 / PRANDTL).powf(9.0 / 16.0)).powf(4.0 / 9.0);
    (0.68 + 0.670 * (m.lift * height.powi(3)).powf(0.25) / spread) * m.conduct / height
}

/// Nusselt's number over the fifth root of Rayleigh's, for a warm part that fades out inside the board and for one
/// that ends at the board's rim.
const FLAT: [f64; 2] = [0.554, 0.647];

/// The film on both faces of a board that lies flat, to the air right over them.
///
/// The formulas in textbooks are for a plate that is warm all over on one face. Used for a warm part of a board they
/// cool about twice too well. The fifth root is that of Schulenberg's formula for level plates (Int. J. Heat Mass
/// Transfer, 1985). The two figures are fitted together with those of `warm_air`.
///
/// shortcut: solved up to a Rayleigh number of 36,000, a board of about 140 mm that is hot all over. Above that the
/// air becomes unsteady and cools better, so larger hot boards come out too warm. Solve or measure some when they
/// matter.
fn flat(air: &Air, patch: Patch) -> f64 {
    let m = mean(air, patch.rise);
    let factor = FLAT[0] + (FLAT[1] - FLAT[0]) * patch.rim;
    factor * (m.lift * patch.size.powi(3)).powf(0.2) * m.conduct / patch.size
}

/// Laminar flow along a plate that is warm over a part of its length only: Incropera and DeWitt, 7.44, on average over
/// that part. Fresh air meets the warm part, so it cools better than the same area of a plate that is warm all over.
/// This is for air that may come from any side (`wind` is for a known one), so the warm part takes the same share of
/// the board's `length` as its size does of the board's, and lies in the middle.
///
/// shortcut: air that one hot part has warmed is taken to be fresh again for the next.
pub(super) fn moving(air: &Air, patch: Patch, length: f64) -> f64 {
    let m = mean(air, patch.rise);
    let warm = patch.share * length;
    let (from, to) = ((length - warm) / 2.0, (length + warm) / 2.0);
    let reynolds = air.speed * to / m.viscosity;
    let late = (1.0 - (from / to).powf(0.75)).powf(2.0 / 3.0);
    0.664 * reynolds.sqrt() * PRANDTL.cbrt() * m.conduct / warm * late
}

pub(super) fn blend(a: f64, b: f64) -> f64 {
    (a.powi(3) + b.powi(3)).cbrt()
}

pub(super) fn radiated(air: &Air, celsius: f64) -> f64 {
    air.emissivity * black(air, celsius)
}

/// W/m²K that a black face radiates to surroundings as warm as the air.
pub(super) fn black(air: &Air, celsius: f64) -> f64 {
    let (t, a) = (celsius + ZERO_C, air.ambient_c + ZERO_C);
    RADIATION * (t * t + a * a) * (t + a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: f64, want: f64) {
        assert!((got / want - 1.0).abs() < 0.02, "{got} W/m²K, not {want}");
    }

    /// Half a metre of plate in air of 27 °C at 5 m/s: 0.664 √157 300 ∛0.707 × 0.0263 / 0.5.
    #[test]
    fn moving_air_follows_the_flat_plate() {
        let air = Air {
            ambient_c: 27.0,
            speed: 5.0,
            ..Air::default()
        };
        let still = Patch {
            rise: 0.0,
            size: 0.125,
            height: 0.5,
            rim: 1.0,
            share: 1.0,
        };
        near(moving(&air, still, 0.5), 12.34);
        // Only a tenth in its middle is warm: 0.664 √(5 × 0.275 / 15.89e-6) ∛0.707 [1 − (9/11)^¾]^⅔ × 0.0263 / 0.05.
        let tenth = Patch { share: 0.1, ..still };
        near(moving(&air, tenth, 0.5), 24.65);
    }
}

//! The electric field a small loop or a short wire makes at a distance, broadside, where it is strongest.
//!
//! Both are exact for a source much smaller than a wavelength (C. A. Balanis, *Antenna Theory*, 3rd ed., Wiley 2005,
//! §4.2 and §5.2). Far away they come to the forms that EMC books use: E = 1.316·10⁻¹⁴ f² A I / r for a loop
//! (C. R. Paul, *Introduction to Electromagnetic Compatibility*, 2nd ed., 2006, §8.1.1) and E = 6.28·10⁻⁷ f L I / r
//! for a wire, twice that for the two wires of a cable that carry it alike (Paul, §8.1.2, and H. W. Ott,
//! *Electromagnetic Compatibility Engineering*, Wiley 2009, §12.2). Nearer, the field is stronger than those say:
//! at 30 MHz and 3 m a loop's by 1.1 dB.

use std::f64::consts::PI;

/// The speed of light, in metres a second.
pub const LIGHT: f64 = 299_792_458.0;
/// The impedance of free space, in ohms.
const FREE_SPACE: f64 = 376.730_313;

/// The floor of an open-area test site or a semi-anechoic room reflects the field, and the antenna is raised to where
/// the two add up: up to twice the field in free space (Ott, §12.1.1, who writes the loop's 1.316·10⁻¹⁴ as 2.63·10⁻¹⁴
/// for this reason).
pub const FLOOR: f64 = 2.0;

/// Volts a metre in free space from a loop of `area` square metres carrying `amps` at `hertz`, `metres` away.
pub fn loop_field(hertz: f64, area: f64, amps: f64, metres: f64) -> f64 {
    let beta = 2.0 * PI * hertz / LIGHT;
    let far = FREE_SPACE * beta * beta * area * amps / (4.0 * PI * metres);
    far * (1.0 + 1.0 / (beta * metres).powi(2)).sqrt()
}

/// Volts a metre in free space from a wire `long` metres carrying `amps` alike along it at `hertz`, `metres` away.
pub fn wire_field(hertz: f64, long: f64, amps: f64, metres: f64) -> f64 {
    let beta = 2.0 * PI * hertz / LIGHT;
    let far = FREE_SPACE * beta * long * amps / (4.0 * PI * metres);
    let x = beta * metres;
    // 1 + 1/(jx) − 1/x²
    far * ((1.0 - 1.0 / (x * x)).powi(2) + 1.0 / (x * x)).sqrt()
}

/// Above this a source `size` metres across is no longer small beside the wavelength. For a square loop of wire a
/// 25th of a wavelength across, NEC-2 finds the field 0.8 dB above the formula with the current at its feed, and at a
/// tenth 8 dB above, as the current grows away from the feed (crates/sim/tests/emissions_nec.py).
pub fn small_below(size: f64) -> f64 {
    LIGHT / (25.0 * size)
}

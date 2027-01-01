//! An estimate of what a board radiates, and how far that is from the limits a product is tested against.
//!
//! These are the textbook estimates of EMC engineering, not a solution of the whole field: the loops of current on the
//! board radiate as small loops, with the area that the loop solver finds on the real copper, and a cable as a short
//! wire. In reading order:
//!
//! - `trapezoid`: the harmonics of a current that switches, and the envelope over them
//! - `radiation`: the field of a small loop and of a short wire
//! - `near_field`: the magnetic field close over the board, from the current the loop solver found, which
//!   `biot_savart` adds up
//! - `pattern`: which way a loop radiates
//! - `limits`: CISPR 32 and FCC Part 15, Class A and B
//!
//! docs/SIMULATION.md says how far the answers can be trusted.

mod biot_savart;
mod limits;
mod near_field;
mod pattern;
mod radiation;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_near_field;
mod trapezoid;

pub use limits::{Class, HIGHEST, LOWEST, Limit, Standard, decibels};
pub use near_field::{FieldMap, field_at, field_map, heights, static_within};
pub use pattern::Pattern;
pub use radiation::{FLOOR, LIGHT, loop_field, small_below, wire_field};
pub use trapezoid::Waveform;

/// Points of the spectrum that is drawn.
const DRAWN: usize = 400;
/// A source repeating slower than this would have too many harmonics to look at one by one.
pub const SLOWEST: f64 = 1e3;

/// What a loop radiates over 30 MHz to 1 GHz, at the distance of the limit.
#[derive(Clone, Debug, PartialEq)]
pub struct Spectrum {
    /// The frequencies it is drawn at, with the envelope of the field there in dBµV/m. Below the source's own
    /// frequency there is nothing, which is `NaN`.
    pub hertz: Vec<f64>,
    pub field: Vec<f64>,
    /// The harmonic that comes closest to the limit, or goes furthest over it, of those where the loop is small.
    pub worst: Option<Worst>,
    /// Above this the loop isn't small beside the wavelength, and nothing is judged.
    pub small_below: f64,
}

/// One harmonic against the limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worst {
    pub hertz: f64,
    /// dBµV/m.
    pub field: f64,
    /// The limit less the field, in dB: below 0 is over it.
    pub margin: f64,
}

/// What a loop of `area` square metres and `size` metres across radiates with a current of `waveform`, measured as
/// `limit` says. Each harmonic is taken as high as the envelope, and the floor of the test site as doubling it.
pub fn loop_spectrum(area: f64, size: f64, waveform: &Waveform, limit: &Limit) -> Spectrum {
    let field = |hertz: f64| {
        let volts = FLOOR * loop_field(hertz, area, waveform.envelope(hertz), limit.metres);
        decibels(volts)
    };
    let hertz = frequencies();
    let drawn = hertz
        .iter()
        .map(|&f| if f < waveform.hertz { f64::NAN } else { field(f) })
        .collect();
    let small = small_below(size);
    let first = (LOWEST / waveform.hertz).ceil().max(1.0) as u64;
    let last = (HIGHEST.min(small) / waveform.hertz).floor() as u64;
    let harmonics = (first..=last).map(|n| n as f64 * waveform.hertz);
    let judged = harmonics.filter_map(|f| {
        let field = field(f);
        Some(Worst {
            hertz: f,
            field,
            margin: limit.at(f)? - field,
        })
    });
    Spectrum {
        hertz,
        field: drawn,
        worst: judged.min_by(|a, b| a.margin.total_cmp(&b.margin)),
        small_below: small,
    }
}

/// The common-mode current a cable `long` metres may carry at `hertz` and still meet `limit`, in amperes: all its
/// wires together, as a current probe round the cable reads. `None` where the cable is a quarter of a wavelength or
/// longer, as a short wire it isn't, or outside the limit's frequencies.
pub fn cable_allowed(long: f64, hertz: f64, limit: &Limit) -> Option<f64> {
    if long >= LIGHT / hertz / 4.0 {
        return None;
    }
    let volts = 10f64.powf(limit.at(hertz)? / 20.0) * 1e-6;
    Some(volts / (FLOOR * wire_field(hertz, long, 1.0, limit.metres)))
}

/// The frequencies of the spectrum, evenly on a log scale.
pub fn frequencies() -> Vec<f64> {
    let step = (HIGHEST / LOWEST).ln() / (DRAWN - 1) as f64;
    (0..DRAWN).map(|n| LOWEST * (step * n as f64).exp()).collect()
}

impl Waveform {
    /// What is wrong with the figures, in words, or `None` if they can be real.
    pub fn problem(&self) -> Option<&'static str> {
        let width = self.duty.min(1.0 - self.duty) / self.hertz;
        if !(SLOWEST..=HIGHEST).contains(&self.hertz) {
            Some("Frequency from 1 kHz to 1 GHz.")
        } else if !(self.duty > 0.0 && self.duty < 1.0) {
            Some("Duty cycle above 0 and below 100 %.")
        } else if !(self.amps > 0.0 && self.amps.is_finite()) {
            Some("Current above 0.")
        } else if !(self.rise >= 1e-12 && self.ramp() <= width) {
            Some("Rise time above 1 ps, and shorter than the pulse.")
        } else {
            None
        }
    }
}

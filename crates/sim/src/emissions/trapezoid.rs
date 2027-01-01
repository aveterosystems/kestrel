//! The spectrum of a trapezoidal waveform: a current that steps up and down with ramps between.
//!
//! C. R. Paul, *Introduction to Electromagnetic Compatibility*, 2nd ed., Wiley 2006, §3.2: a train of trapezoids of
//! height A, period T, width τ between the halfway points and rise and fall τr has the one-sided harmonics
//! c_n = 2Aτ/T · |sin(nπτ/T)/(nπτ/T)| · |sin(nπτr/T)/(nπτr/T)|. They lie under an envelope that is flat at 2Aτ/T up to
//! 1/(πτ), falls by 20 dB a decade up to 1/(πτr), and by 40 dB a decade after that.

use std::f64::consts::PI;

/// A current that repeats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waveform {
    /// How often it repeats.
    pub hertz: f64,
    /// From 10 to 90 % of its height, in seconds. Falling takes as long.
    pub rise: f64,
    /// The share of a period it is high, between the halfway points.
    pub duty: f64,
    /// Its height, from low to high.
    pub amps: f64,
}

/// A straight ramp takes 0.8 of its whole time from 10 to 90 %.
const TEN_TO_NINETY: f64 = 0.8;

impl Waveform {
    /// The whole time of a ramp, from 0 to 100 %, in seconds.
    pub fn ramp(&self) -> f64 {
        self.rise / TEN_TO_NINETY
    }

    /// The amplitude of the nth harmonic, in amperes.
    pub fn harmonic(&self, n: u32) -> f64 {
        let x = f64::from(n) * PI;
        2.0 * self.amps * self.duty * sinc(x * self.duty).abs() * sinc(x * self.ramp() * self.hertz).abs()
    }

    /// The envelope over every harmonic at a frequency, in amperes: no harmonic there is larger.
    pub fn envelope(&self, hertz: f64) -> f64 {
        let [first, second] = self.corners();
        let falls = |corner: f64| if hertz > corner { corner / hertz } else { 1.0 };
        2.0 * self.amps * self.narrower() * falls(first) * falls(second)
    }

    /// The two corners of the envelope, in hertz: 1/(πτ) and 1/(πτr).
    pub fn corners(&self) -> [f64; 2] {
        [1.0 / (PI * self.narrower() / self.hertz), 1.0 / (PI * self.ramp())]
    }

    /// High for 90 % has the harmonics of high for 10 %, as the one is the other upside down, so the narrower of the
    /// two gives the closer envelope.
    fn narrower(&self) -> f64 {
        self.duty.min(1.0 - self.duty)
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 { 1.0 } else { x.sin() / x }
}

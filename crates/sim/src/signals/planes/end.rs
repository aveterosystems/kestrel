//! A straight end of the planes, at which waves turn back.
//!
//! The space between two planes is thin against a wave, so hardly anything gets out at its end: no
//! current flows there, and waves come back as from a mirror. What stands before a mirror looks as if it
//! stood behind it too.

use super::Number;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    /// Any place on it, in metres.
    pub at: [f64; 2],
    /// Which way it runs, in radians.
    pub angle: f64,
}

impl End {
    /// How far off a place is, and on which side.
    pub fn from(&self, place: [f64; 2]) -> f64 {
        let (sin, cos) = self.angle.sin_cos();
        (place[1] - self.at[1]) * cos - (place[0] - self.at[0]) * sin
    }

    /// Where the image of a place is.
    pub fn image(&self, place: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.angle.sin_cos();
        let twice = 2.0 * self.from(place);
        [place[0] + twice * sin, place[1] - twice * cos]
    }

    /// A wave of some order becomes one that turns the other way. This is by how much its phase moves.
    /// Electric waves come back upright and magnetic ones upside down.
    pub fn turned(&self, order: i32, magnetic: bool) -> Number {
        let upright = if magnetic { -1.0 } else { 1.0 };
        Number::cis(2.0 * f64::from(order) * self.angle) * upright
    }
}

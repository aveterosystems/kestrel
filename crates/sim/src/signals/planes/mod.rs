//! Vias through a stack of planes, from Maxwell's equations as a series.
//!
//! The planes are thin and have no end, the barrels are round, and all metal is perfect. Where a
//! barrel is not joined to a plane it passes through a round opening. Signal vias leave the stack at
//! both ends into coaxial lines. For that shape nothing is left out but the end of the series.
//! docs/RETURN_PATHS.md derives it, and says how far a real via is from that shape.
//!
//! - `stack`: joining the spaces between the planes, which share the fields in their openings
//! - `space`: one such space, from the field in its openings to their currents
//! - `store`: what is kept from one via to the next
//! - `end`: a straight end of all the planes
//! - `barrels`: how waves run between all the barrels in it
//! - `patterns`: the shapes a field can have across an opening
//! - `bessel`: the waves around a barrel
//! - `matrix`: small sets of equations with complex figures
//! - `scatter`: from the currents to the power that is lost
//! - `field`: the voltage between two planes, anywhere between the barrels

mod barrels;
mod bessel;
mod end;
mod field;
mod matrix;
mod patterns;
mod scatter;
mod space;
mod stack;
mod store;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_3d;
#[cfg(test)]
mod tests_field;
#[cfg(test)]
mod tests_field_3d;
#[cfg(test)]
mod tests_real;

use complex_bessel::Complex;

pub(super) use end::End;
pub(super) use field::Field;
pub(super) use scatter::{Lines, Scattering};
pub(super) use stack::{Barrel, Gap, Meets, Planes};
pub(super) use store::Store;

pub(super) type Number = Complex<f64>;

const J: Number = Number::new(0.0, 1.0);

/// How fast a wave fades with distance, from the square of it. One that does not fade runs outwards.
fn outwards(square: Number) -> Number {
    // A signal that fades in time puts it above zero, and rounding may put a plain zero on either side.
    Number::new(square.re, square.im.abs()).sqrt()
}

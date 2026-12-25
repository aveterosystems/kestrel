//! Checks of a footprint by itself, as the footprint editor runs them after each change: that it has a closed
//! courtyard, that pads of other numbers do not overlap, and that silkscreen keeps off the pads.
//!
//! - `courtyard`: whether there is one, and whether it closes
//! - `pads`: pads that overlap
//! - `silk`: silkscreen over pads

mod courtyard;
mod pads;
mod silk;
#[cfg(test)]
mod tests;

use ecad_model::{Footprint, Layer, Point};

/// Something in the footprint a finding is about, by its place in its list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    Pad(usize),
    Shape(usize),
}

/// One thing that is wrong with a footprint, in words for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub text: String,
    pub subjects: Vec<Subject>,
    pub at: Point,
}

/// Everything that is wrong with a footprint that stands at the origin, read for `layers`.
pub fn check(footprint: &Footprint, layers: &[Layer]) -> Vec<Finding> {
    let mut found = courtyard::check(footprint, layers);
    found.extend(pads::check(footprint, layers));
    found.extend(silk::check(footprint, layers));
    found
}

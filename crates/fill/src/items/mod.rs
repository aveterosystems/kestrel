//! What copper has to keep away from, and the outline of each thing.
//!
//! - `pad`: pads and their holes
//! - `track`: tracks and vias
//! - `drawing`: lines, boxes and the like, on copper or on the board's edge
//! - `lettering`: texts
//! - `nearby`: finding the items in a place

mod drawing;
mod lettering;
mod nearby;
mod pad;
#[cfg(test)]
mod tests;
mod track;

pub(crate) use drawing::{CURVE, box_line, drawing_outline, flat_curve};
pub(crate) use lettering::{letters, text_box};
pub(crate) use nearby::{EdgeLine, Entry, Nearby};
pub(crate) use pad::{hole_outline, pad_middle, pad_outline, upright_outline};
pub(crate) use track::{track_outline, via_hole_outline, via_outline};

use ecad_model::{Footprint, Placement};

/// Where the parts of an item are measured from.
pub(crate) fn place_of(footprint: Option<&Footprint>) -> Placement {
    footprint.map(|f| f.place).unwrap_or_default()
}

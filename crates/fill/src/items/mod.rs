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

pub use lettering::Strokes;

pub(crate) use drawing::{drawing_outline, flat_curve, plain_box};
pub(crate) use lettering::{letters, text_box};
pub(crate) use nearby::{EdgeLine, Entry, Nearby};
pub(crate) use pad::{hole_outline, pad_middle, pad_outline, upright_outline};
pub(crate) use track::{track_outline, via_hole_outline, via_outline};

use ecad_model::{Footprint, NetId, Pad, Placement, Shape, Text, Track, Via, Zone};

use crate::settings::PadId;

/// Something copper may have to keep away from.
#[derive(Clone, Copy, Debug)]
pub enum Item<'a> {
    Track(&'a Track),
    Via(&'a Via),
    Pad(&'a Footprint, &'a Pad, PadId),
    /// Drawn on the board, or in a footprint.
    Shape(Option<&'a Footprint>, &'a Shape),
    Text(Option<&'a Footprint>, &'a Text),
    Area(&'a Zone),
}

impl Item<'_> {
    pub fn net(&self) -> NetId {
        match self {
            Self::Track(t) => t.net,
            Self::Via(v) => v.net,
            Self::Pad(_, p, _) => p.net,
            Self::Shape(_, s) => s.net,
            Self::Text(..) => NetId::NONE,
            Self::Area(z) => z.net,
        }
    }
}

/// Where the parts of an item are measured from.
pub(crate) fn place_of(footprint: Option<&Footprint>) -> Placement {
    footprint.map(|f| f.place).unwrap_or_default()
}

//! Dimensions on the board: placing them by clicks, and changing what they measure and how they look.
//!
//! What each is drawn as is up to `ecad_dimension`, and putting it on the board to `ecad_edit`. The clicks come by way
//! of `outlines`, as this is one of the tools that draw on the board, and so do the grips.
//!
//! - `choices`: what the tool makes next, which is remembered between runs
//! - `anchors`: the pads, ends and corners that a measured place lands on
//! - `placing`: from the clicks to a dimension on the board, and what is drawn over it meanwhile
//! - `changing`: the dimension that the panel is about, and changing it
//! - `panel`, `boxes`: its properties, and those that are typed

mod anchors;
mod boxes;
mod changing;
mod choices;
mod panel;
mod placing;

pub(crate) use boxes::DIMENSION_WORDS;
pub(crate) use changing::{count_of, with_whole_dimensions};
pub(crate) use choices::{DimensionChoices, KINDS, Kind};

//! What dimensions measure, and the lines and the text that are drawn for them, as KiCad draws them.
//!
//! In reading order:
//!
//! - `value`: what is measured, and the text for it
//! - `placing`: following the pointer while one is placed, and where its text stands
//! - `drawing`: its lines, arrows and text as [drawings](Drawn) on the board
//! - `grips`: what it is taken by to change it
//! - `text_frame`: where the text is, so that lines stop there

mod drawing;
mod grips;
mod placing;
mod text_frame;
mod value;

pub use drawing::{Drawn, drawn, usual_past};
pub use grips::{Grip, drag, grips, has_crossbar};
pub use placing::{crossbar_to, end_at, settle, text_beside};
pub use value::{measured, number};

use ecad_model::Point;

pub(crate) type Line = (Point, Point);

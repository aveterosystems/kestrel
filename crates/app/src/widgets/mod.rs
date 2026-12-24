//! The small pieces every part of the window is made of.
//!
//! - `buttons`: things to press; `highlight`: what lights up under the pointer
//! - `segments`: a row of choices with one marked; `ticks`: a switch with a name; `slider`
//! - `fields`: text boxes, and buttons that open a list; `tooltip`
//! - `sliding`: the mark that slides to what is chosen
//! - `scrolling`: scroll bars, and bringing what has the keyboard into view
//! - `icons`: every icon; `motion`: how things move; `place`: putting things at a place in the window

mod buttons;
mod fields;
mod highlight;
pub mod icons;
mod motion;
mod place;
mod scrolling;
mod segments;
mod slider;
mod sliding;
mod ticks;
mod tooltip;

pub use buttons::*;
pub use fields::*;
pub use highlight::*;
pub use icons::{icon, turned};
pub use motion::*;
pub use place::*;
pub use scrolling::*;
pub use segments::*;
pub use slider::*;
pub use sliding::*;
pub use ticks::*;
pub use tooltip::*;

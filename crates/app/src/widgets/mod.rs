//! The small pieces every part of the window is made of.
//!
//! - `buttons`: things to press; `highlight`: what lights up under the pointer
//! - `surface`: what floats over the window, and headings on it; `rows`: names with their figures, and columns; `compared`: figures before and after
//! - `chips`: small buttons that stay pressed; `segments`: a row of choices with one marked; `tiles`: choices that are drawn; `tabs`; `ticks`: a switch with a name; `slider`; `colour`: a colour to choose, and the picker for it
//! - `bars`: how much is used, and where a figure stands among those allowed
//! - `fields`: text boxes, and buttons that open a list, framed or for a row of the panel; `tooltip`
//! - `marked`: names with bars and lowered letters
//! - `sideways`: words along the edge of the window
//! - `sliding`: the mark that slides to what is chosen; `settling`: things in a row that glide to new places in it
//! - `scrolling`: scroll bars, and bringing what has the keyboard into view
//! - `drawn`: words, lines and dots in charts and drawings
//! - `icons`: every icon; `motion`: how things move; `shimmer`: words that are still being worked on; `place`: putting things at a place in the window

mod bars;
mod buttons;
mod chips;
mod colour;
mod compared;
mod drawn;
mod fields;
mod highlight;
pub(crate) mod icons;
mod marked;
mod motion;
mod place;
pub(crate) mod rows;
mod scrolling;
mod segments;
mod settling;
mod shimmer;
mod sideways;
mod slider;
mod sliding;
mod surface;
mod tabs;
mod ticks;
mod tiles;
mod tooltip;

pub(crate) use bars::*;
pub(crate) use buttons::*;
pub(crate) use chips::*;
pub(crate) use colour::*;
pub(crate) use compared::*;
pub(crate) use drawn::*;
pub(crate) use fields::*;
pub(crate) use highlight::*;
pub(crate) use icons::{icon, turned};
pub(crate) use marked::*;
pub(crate) use motion::*;
pub(crate) use place::*;
pub(crate) use scrolling::*;
pub(crate) use segments::*;
pub(crate) use settling::settling;
pub(crate) use shimmer::*;
pub(crate) use sideways::sideways;
pub(crate) use slider::*;
pub(crate) use sliding::*;
pub(crate) use surface::*;
pub(crate) use tabs::*;
pub(crate) use ticks::*;
pub(crate) use tiles::*;
pub(crate) use tooltip::*;

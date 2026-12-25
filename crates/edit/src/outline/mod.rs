//! Outlines drawn by clicks, for areas and the edge of the board, and the corners of those that are there.
//!
//! - `bend`: the way from the last corner to the pointer, at 45°, 90°, any angle, or as an arc
//! - `drawing`: an outline while it is being clicked, and what it becomes when it is closed
//! - `crossing`: whether an outline crosses itself
//! - `corners`: the corners of an area or drawing, to move, add and take away, each as one command

mod bend;
mod corners;
mod crossing;
mod drawing;

pub use bend::Bend;
pub use corners::{Grip, drag_grip, edges, grips, remove_corner};
pub use drawing::{Drawing, Leg};

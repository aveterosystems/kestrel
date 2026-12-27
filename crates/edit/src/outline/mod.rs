//! Outlines and drawings made by clicks, for areas, the edge of the board and drawings on any layer, and the corners of
//! those that are there.
//!
//! - `bend`: the way from the last corner to the pointer, at 45°, 90°, any angle, or as an arc
//! - `drawing`: an outline while it is being clicked, and what it becomes when it is closed
//! - `crossing`: whether an outline crosses itself
//! - `shapes`: lines, arcs, circles, boxes and outlines drawn on any layer, on a board or in a footprint
//! - `corners`: the corners of an area or drawing, to move, add and take away, each as one command
//! - `moved`: a shape with a corner somewhere else, also for the shapes of a sheet

mod bend;
mod corners;
mod crossing;
mod drawing;
mod moved;
mod shapes;

pub use bend::{Bend, corners as way};
pub use corners::{Grip, drag_grip, edges, grips, remove_corner};
pub use drawing::{Drawing, Leg};
pub(crate) use moved::{box_corners, corner_moved};
pub use shapes::{ShapeTool, leg_shape};

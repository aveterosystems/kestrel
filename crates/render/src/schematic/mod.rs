//! One use of a schematic sheet, drawn and picked the way a board is.
//!
//! - `scene`: everything on it, and where it can be clicked
//! - `view` and `theme`: how it is looked at, and its colours
//! - `draw`: what each thing looks like
//! - `painter`: collects that as lists for the graphics card
//! - `light`: how light travels along a net's wires
//! - `pick`: what is under a point or in a box
//! - `render`: the drawing itself

mod draw;
mod light;
mod painter;
mod pick;
mod render;
mod scene;
mod theme;
mod view;

pub use light::SheetLight;
pub use render::{GpuSheet, SheetRenderer};
pub use scene::SheetScene;
pub use theme::SheetTheme;
pub use view::SheetView;

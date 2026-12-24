//! One use of a schematic sheet, drawn and picked the way a board is.
//!
//! - `scene`: everything on it, and where it can be clicked
//! - `patch`: the same after an edit, with only what changed drawn anew
//! - `view` and `theme`: how it is looked at, and its colours
//! - `draw`: what each thing looks like
//! - `letters`: the font texts are drawn with
//! - `painter` and `steps`: collect that as lists for the graphics card, and put them in order
//! - `light`: how light travels along a net's wires
//! - `pick`: what is under a point or in a box
//! - `render`: the drawing itself

mod draw;
mod letters;
mod light;
mod painter;
mod patch;
mod pick;
mod render;
mod scene;
mod steps;
mod theme;
mod view;

pub use letters::Lettering;
pub use light::SheetLight;
pub use render::{GpuSheet, SheetRenderer};
pub use scene::SheetScene;
pub use theme::SheetTheme;
pub use view::SheetView;

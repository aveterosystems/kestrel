//! One use of a schematic sheet, drawn and picked the way a board is.
//!
//! - `scene`: everything on it, and where it can be clicked
//! - `patch`: the same after an edit, with only what changed drawn anew
//! - `view` and `theme`: how it is looked at, and its colours
//! - `style`: what the user chooses about how it is drawn
//! - `net_colours`: wires in the colours of their nets
//! - `symbol_style`: symbols the European or the American way
//! - `draw`: what each thing looks like
//! - `hops`: wires that hop over others
//! - `letters`: the font texts are drawn with
//! - `painter` and `steps`: collect that as lists for the graphics card, and put them in order
//! - `light`: how light travels along a net's wires
//! - `print`: the same drawing as plain lines, areas and texts, for a PDF
//! - `pick`: what is under a point or in a box
//! - `render`: the drawing itself

mod draw;
mod hops;
mod letters;
mod light;
mod net_colours;
mod painter;
mod patch;
mod pick;
mod print;
mod render;
mod scene;
mod steps;
mod style;
mod symbol_style;
mod theme;
mod view;

pub use letters::{Lettering, Placed};
pub use light::SheetLight;
pub use print::{Printed, PrintedText, SheetPrint};
pub use render::{GpuSheet, SheetRenderer};
pub use scene::SheetScene;
pub use style::SheetStyle;
pub use symbol_style::SymbolStyle;
pub use theme::SheetTheme;
pub use view::SheetView;

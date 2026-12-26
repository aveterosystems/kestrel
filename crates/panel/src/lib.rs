//! Manufacturing panels: copies of a board in rows and columns, held by rails with fiducials and tooling holes, and
//! joined by V-score lines or by tabs with mouse bites. A panel is a new KiCad board file, as KiKit makes them; the
//! board itself is never changed.
//!
//! [`panel`] makes the board file and [`project`] the project file beside it, whose net classes follow the copies'
//! renamed nets.
//!
//! In reading order:
//! - `layout`: what the user chooses, and where the copies and rails go.
//! - `make`: the whole file.
//! - `copies`: the board's items for one copy, moved; `rename`: the nets and ids of each copy.
//! - `joins`: tabs with mouse bites, and V-score lines.
//! - `rails`: rails, fiducials and tooling holes; `footprints`: the footprints the panel adds.
//! - `outline`: the panel's outline, and lines drawn for the maker.
//! - `project`: the project file.

mod copies;
mod footprints;
mod joins;
mod layout;
mod make;
mod outline;
mod project;
mod rails;
mod rename;

pub use layout::{Joins, Layout};
pub use make::{Panel, panel};
pub use project::project;

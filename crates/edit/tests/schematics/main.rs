//! Changes to schematics, on small sheets made by hand and on KiCad's own projects.
//!
//! `cargo test --release -p ecad-edit --test schematics -- --ignored --nocapture` runs those that need the
//! projects and KiCad.

mod copying;
mod corners;
mod corpus;
mod drawing;
mod finding;
mod gaps;
mod library_parts;
mod made_up;
mod moving;
mod netlists;
mod numbering;
mod old_files;
mod pictures;
mod placing;
mod properties;
mod saved;
mod shapes;
mod sheet_files;
mod small;
mod tables;
mod taken_in;
mod times;
mod titles;
mod wiring;

#[path = "../../../kicad/tests/common/mod.rs"]
mod common;

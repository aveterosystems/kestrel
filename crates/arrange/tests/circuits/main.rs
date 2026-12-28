//! Circuits as people build them, drawn and then read back.
//!
//! `cargo test --release -p ecad-arrange --test circuits -- --ignored --nocapture` runs those that need KiCad and its
//! libraries. `PICTURES=folder` keeps a picture of each, and `ONLY=buck` takes the circuits with this in their names.

mod again;
mod changes;
mod demos;
mod made;
mod read_back;
mod same_circuit;
mod steps;
mod style;
mod words;

#[path = "../../../kicad/tests/common/mod.rs"]
mod common;

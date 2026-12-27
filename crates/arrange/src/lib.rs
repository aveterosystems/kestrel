//! Draws a readable schematic from parts and what joins them.
//!
//! [`arrange`] takes a [`Request`], which names parts and pins and no coordinates, and gives back a [`Drawing`]: the
//! commands for [`ecad_edit::schematic`] that put it on the sheet.
//!
//! ```no_run
//! # use std::sync::Arc;
//! # use ecad_arrange::*;
//! # fn show(schematic: &ecad_model::Schematic, resistor: Arc<ecad_model::SymbolDef>) -> Result<(), Error> {
//! let request = Request {
//!     // A new part, joined to parts and nets that are there.
//!     parts: vec![NewPart::new(resistor, "R?")],
//!     nets: vec![Join::of(Some("SDA"), &["R?.1", "U1.5"]), Join::of(Some("+3V3"), &["R?.2"])],
//!     // R5 comes off its net, and is drawn again where it fits.
//!     again: vec!["R5".into()],
//!     cut: vec![Pin::read("R5.1")],
//!     ..Request::default()
//! };
//! let drawing = arrange(schematic, &request, Watch::default())?;
//! // `History::apply_as_one(&drawing.outcomes, "Draw circuit")` makes it one step.
//! # Ok(())
//! # }
//! ```
//!
//! In reading order:
//! - `request` and `drawing`: what goes in and what comes out.
//! - `run`: from one to the other, with the proof that the drawing joins what was asked for.
//! - `circuit`: the parts and nets to draw, read from the request and the schematic.
//! - `squares` and `symbols`: the grid, and how much room symbols, texts and labels take on it.
//! - `patch` and `plain`: pieces of the drawing, and the plainest way to make them.
//! - `anchors` and `paper`: where what is on the sheet can be joined, and where there is room beside it.
//! - `writing`: the commands for the schematic.
//! - `figures`: how easy a sheet is to read.

// The plain drawing doesn't use all of the measuring yet.
#![allow(dead_code)]

mod anchors;
mod circuit;
mod drawing;
mod figures;
mod paper;
mod patch;
mod plain;
mod request;
mod run;
mod squares;
mod symbols;
mod writing;

pub use drawing::{Drawing, Error, Figures, Progress, Watch};
pub use figures::figures;
pub use request::{Join, NewPart, Pin, Request};
pub use run::arrange;

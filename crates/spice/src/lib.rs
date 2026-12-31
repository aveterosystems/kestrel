//! Circuit simulation: the SPICE models of a schematic's parts, its netlist, and ngspice's answers.
//!
//! The models are read from KiCad's `Sim.*` fields as KiCad 7 to 10 write them, and from the fields
//! of KiCad 6 as KiCad migrates them, so that a project simulates here as it does in KiCad. Nothing
//! here needs a window.
//!
//! In reading order:
//!
//! - `value` reads and writes numbers in KiCad's and SPICE's notation.
//! - [`fields`] are the `Sim.*` fields of a part, those older KiCad wrote, and the model its Value
//!   implies.
//! - [`library`] reads the `.model` and `.subckt` files the fields name.
//! - [`model`] makes the model of a part and the lines it writes.
//! - [`netlist`] puts the parts of every sheet together, as `kicad-cli` writes them.
//! - [`run`] runs ngspice on a netlist for one analysis and reads its results.
//! - [`runs`] runs it many times with parts changed: sweeps, tuning, Monte Carlo and worst case.
//! - [`workbook`] keeps the analyses and the signals plotted, in KiCad's simulator workbook.

pub mod fields;
pub mod library;
pub mod model;
pub mod netlist;
pub mod run;
pub mod runs;
mod value;
pub mod workbook;

pub use fields::Fields;
pub use library::{Library, Project};
pub use model::{Element, Model};
pub use netlist::{Netlist, PartProblem};
pub use run::{Analysis, NO_NGSPICE, Results, STOPPED, Scale, Setting, Vector};
pub use value::{engineering, number, spice_number, to_spice};
pub use workbook::{Tab, Workbook};

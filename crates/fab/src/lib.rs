//! What a board maker and an assembler need, made from a board: Gerber X2 files of every layer with a
//! job file, Excellon drill files with maps, part positions, a parts list,
//! the whole board in IPC-2581 and ODB++, and a netlist for testing it bare.
//!
//! [`export`] writes them all into a folder or a zip file, and tells what it wrote and what is not in
//! the files as it was meant. [`make`] gives the same files in memory, and [`write`] puts them there. In
//! between, [`strangers`] tells which files of others would be written over.
//!
//! ```no_run
//! use ecad_fab::{Options, Program, Target, export};
//!
//! # fn run(board: &ecad_model::Board) -> std::io::Result<()> {
//! let program = Program {
//!     vendor: "Example".into(),
//!     name: "Example".into(),
//!     version: "1.0".into(),
//! };
//! let report = export(board, &Options::new("amplifier", program), &Target::Folder("fab".into()))?;
//! for finding in &report.findings {
//!     println!("{finding}");
//! }
//! # Ok(())
//! # }
//! ```
//!
//! In reading order:
//! - `options`: what the caller chooses.
//! - `finding`: what the caller should tell the user.
//! - `progress`: how far the work is, and stopping it.
//! - `set`: the whole set of files, and writing it.
//! - `image`: what is on a layer.
//! - `drawing`: the same as plain lines and areas, for a drawing of the board.
//! - `covered`: the same as filled areas, and the board's body, for a solid model of the board.
//! - `outline`: the board's outline, joined from its edge.
//! - `gerber`: writing a layer as a Gerber file.
//! - `drill`: Excellon files and drill maps.
//! - `job`: the Gerber job file.
//! - `ipc2581`: the whole board in one IPC-2581 file; `odb`: the same as an ODB++ product.
//! - `parts`: the parts list, on screen and as a file.
//! - `assembly`: part positions, and rows as CSV.
//! - `test_netlist`: the IPC-D-356A netlist for testing a bare board.
//!
//! What texts say, and their letters, come from `ecad-text`.

mod assembly;
mod covered;
mod drawing;
mod drill;
mod finding;
mod gerber;
mod image;
mod ipc2581;
mod job;
mod odb;
mod options;
mod outline;
mod parts;
mod progress;
mod set;
mod test_netlist;

pub use covered::{body, covered};
pub use drawing::{Copper, CopperKind, Drawn, copper, drawing, holes};
pub use finding::{Finding, FindingKind};
pub use image::union;
pub use options::{Contents, Options, Program};
pub use parts::{Column, ListChoice, ListColumn, PartsLine, PartsList, Placed, Review, columns_of, first_pad};
pub use progress::Progress;
pub use set::{File, Report, Set, Sums, Target, Written, export, make, make_watched, safe_name, strangers, write};

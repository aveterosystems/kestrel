//! The board as solids for mechanical design: its body with its outline, cut-outs and holes, its outer copper and
//! silkscreen if asked for, and the 3D models of its parts where they stand, written as one STEP file (AP214).
//!
//! Parts get the STEP model their footprint names, as KiCad's exporter places it, or Kestrel's own generic model when
//! that cannot be found or read. [`step`] makes the file and tells what is not in it as it was meant.
//!
//! In reading order:
//! - `choice`: what goes in, and what came out.
//! - `frame`: from the board's nanometres, y down, to the file's millimetres, y up, with the bottom of the laminate
//!   at z = 0, as in KiCad's files.
//! - `export`: the whole file.
//! - `layers`: the body, the copper and the silkscreen as raised areas.
//! - `parts`: the models of the parts.

mod choice;
mod export;
mod frame;
mod layers;
mod parts;

pub use choice::{Choice, Made};
pub use export::{step, steps};

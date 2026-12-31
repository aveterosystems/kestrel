//! Every change to a board as a command that can be undone, and in [`schematic`] every change to a schematic.
//!
//! A [`Command`] says what to do to which items. [`Command::on`] works out the board as it would be, which
//! is the preview of a drag. [`History::apply`] does the same and remembers how to go back: one command is
//! one step, so a drag previews as often as it likes and applies once, when it ends.
//!
//! An [`Item`] is a place in one of the board's lists, so it holds for one version of the board only. Every
//! step gives a [`Change`], and [`Change::follow`] carries a selection over it. What was deleted drops out of
//! the selection. When an undo brings it back it has its old number again and stands in [`Change::added`], so
//! that is what to select then.
//!
//! The copper of areas follows from the rest of the board. [`History::follow`] takes it over once it is worked out,
//! and it then comes and goes with the step before it.
//!
//! [`gather`] puts chosen parts side by side, and [`pack`] does that with any boxes.
//!
//! A [`Block`] is parts that are laid out, and finds the others that can be laid out like them.
//!
//! [`outline`] draws new outlines by clicks and changes the corners of those that are there, each as a [`Command`].
//!
//! In reading order: `item`, `groups`, `command`, `motion`, `bounds`, `change`, `copper`, `label`, `step`,
//! `history`, then `outline` and `schematic`. `footprint` does the same for a footprint of a library by itself, in
//! the footprint editor, and `symbol` for a symbol of a library, in the symbol editor. `steps` is the history those
//! two share. `page` is the size and the title block of a board or a sheet.

mod bounds;
mod change;
mod check_edit;
mod command;
mod copper;
pub mod footprint;
mod groups;
mod history;
mod item;
mod label;
mod motion;
pub mod outline;
mod packing;
mod page;
mod repeat;
pub mod schematic;
mod step;
mod steps;
pub mod symbol;

pub use bounds::{around, body, grip};
pub use change::{Change, Touched};
pub use check_edit::CheckEdit;
pub use command::{
    Anchor, AreaSetting, Array, Clipboard, Command, CoverPart, Edge, Error, HoleKind, Insulation, Laying, MAKER_LIMITS,
    MAKER_LIMITS_READ, MakerLimits, MountingHole, NamePlace, NetEdit, New, Origin, Outcome, PadUpdate, PartPlace,
    PartUpdate, Pivot, Relayered, STANDARDS, Setting, SheetSetting, StackEdit, StackWish, Standard, TestPoint,
    TextSetting, Update, Uses, Violation, add_area, add_layers, class_fits, dimension_number, is_plated_hole,
    is_read_from_below, is_symmetric, join_gently, layers_that_go, movable, name_of_part, opposite, remove_layers,
    restack, roughness_fits, signal_checks_fit, spans_in_use, test_point_checks_fit, what_is_on,
};
pub use groups::Groups;
pub use history::History;
pub use item::{Axis, Item};
pub use motion::part_at;
pub use packing::{Packed, gather, pack};
pub use page::{PageSetting, TitleLine};
pub use repeat::{Block, Twin};

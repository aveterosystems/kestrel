//! Every change to a schematic as a command that can be undone.
//!
//! It works like the board: [`Command::on`] gives the schematic as it would be, which is the preview of a drag,
//! and [`History::apply`] does the same as one step that can be undone. A [`SheetItem`] holds for one version of
//! the schematic only, and [`Change::follow`] carries a selection over a step.
//!
//! In reading order:
//! - `item` is what a command works on, `command` what it does, `change` what it did, and `history` the way back.
//! - `draft` holds the schematic while a command works on it, `uses` where its sheets are used, and `work` one
//!   sheet, with `library` for its drawings of symbols and `names` for new uuids.
//! - `motion` moves and turns single things. `contacts` finds where things join, and `wiring` keeps the wires on
//!   them in order.

mod change;
mod command;
mod contacts;
mod draft;
mod history;
mod item;
mod library;
mod motion;
mod names;
mod uses;
mod wiring;
mod work;

pub use change::Change;
pub use command::{
    Clipboard, Command, Count, Error, FieldSetting, New, NewSheet, NewSymbol, Numbering, Order, Outcome, Parts, Pivot,
    References, Setting, SheetSource, Wires,
};
pub use history::History;
pub use item::SheetItem;
pub use wiring::{Corners, elbow, stretch_around};

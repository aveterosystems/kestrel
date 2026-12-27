//! Every job that can be done to a board as a whole, such as routing nets or fanning out a part, in one list. The
//! window and the assistant both run them from here, so what one can do the other can too, and both say the same of it.
//!
//! In reading order:
//!
//! - `action`: an [`Action`] with all it needs to know, and what [comes of it](Done)
//! - `kinds`: one file for each kind of action: what it takes, how it runs and what it says
//! - `list`: [all of them](ALL), by the names the assistant uses
//! - [`names`]: parts, nets and layers by what people call them
//! - `given`: reading what an action was given by name
//! - [`words`]: lengths, counts and lists in what is said
//! - `ground`: the board and its rules as the router needs them
//! - `draft`: a copy of the board that actions are tried on

mod action;
mod draft;
mod given;
mod ground;
mod kinds;
mod list;
pub mod names;
pub mod words;

pub use action::{Action, Done, Run};
pub use draft::{Draft, Size, Taken};
pub use ground::{strokes_of, world_of};
pub use list::{ALL, Kind, find};

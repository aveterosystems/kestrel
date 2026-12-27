//! Changes that the assistant made in a draft, for the user to accept or reject. The design stays as it is until then.
//!
//! - `work`: what the changes come to: connections, checks and copper, before and after
//! - `loaded`: what voltage they lose and how warm they get with their loads
//! - `live`: watching them being made
//! - `showing`: having a look at them on the board and the sheets, as a step that is taken back again
//! - `marks`: what is drawn round the changes; `differs`: which those are when the whole board is another one
//! - `deciding`: accepting and rejecting them
//! - `library`: the symbols and footprints among them, which go into the project's library with the rest and out of it
//!   when that is undone; `new_parts`: the window to look at them
//! - `new_models`: what the window for new parts says of a 3D model: its solids, their sizes and the drawing
//! - `card`: the card in the Assistant panel, and the switch over the drawings

mod card;
mod deciding;
mod differs;
mod library;
mod live;
mod loaded;
mod marks;
mod new_models;
mod new_parts;
mod showing;
mod work;

use std::{collections::BTreeMap, sync::Arc};

use ecad_edit::{Command, History, schematic};
use ecad_model::Schematic;
use ecad_parts::MadeParts;
use ecad_render::Mark;

use library::Kept;
use live::Live;
use loaded::Loaded;
use new_parts::LookedAt;
pub(crate) use showing::STEP;
#[cfg(test)]
pub(crate) use showing::TRYING;
pub(crate) use work::{Count, Offer, State};
use work::{Figures, Working};

use crate::{design::Design, drawings::shows::BoardShows, workspace::Selection};

/// What there is to decide on.
#[derive(Default)]
pub(crate) struct Proposals {
    open: Option<Proposal>,
    /// What the assistant is working on, before it is one.
    live: Live,
    /// The parts of those that were accepted, to follow undo and redo.
    kept: Vec<Kept>,
    /// The parts of `open` in their window.
    pub(crate) looked_at: LookedAt,
    /// The checks of one that is on its way.
    _working: Option<Working>,
}

/// Changes to the design that wait for the user.
struct Proposal {
    /// What each change came to, in a sentence.
    said: Vec<String>,
    commands: Vec<Command>,
    /// In place of the commands, where the board gets other copper layers.
    whole: Option<Whole>,
    /// Symbols and footprints for the project's library.
    made: MadeParts,
    /// New parts whose values hang on a datasheet that wasn't read.
    unread: Vec<String>,
    /// The schematic with the changes, if any are to it.
    sheets: Option<Schematic>,
    /// The states of the board and the schematic they are for, as the histories count them. `None` if those were gone
    /// when they came.
    state: Option<(u64, u64)>,
    /// The design as it is and with the changes, or why that can't be said. `None` until it is worked out.
    figures: Option<Result<[Figures; 2], String>>,
    /// The same of voltage drop and heat, which come after those.
    loaded: Option<Loaded>,
    /// The changes while they are on show.
    shown: Option<Shown>,
}

/// A board that no commands lead to, as it has other copper layers: the design with it, and what each copper layer
/// that stays is called there.
#[derive(Clone)]
pub(crate) struct Whole {
    pub design: Arc<Design>,
    pub names: BTreeMap<String, String>,
}

struct Shown {
    /// The design before, if the changes begin a board or go over to another whole one.
    before: Option<Arc<Design>>,
    /// How many files the history had then.
    files: usize,
    /// Which layers were on show.
    shows: BoardShows,
    /// All steps without the changes, to go back to.
    history: History,
    sheets: schematic::History,
    /// What was selected then.
    selection: Selection,
    marks: Vec<Mark>,
    /// Each with the use of a sheet it is on.
    sheet_marks: Vec<(usize, Mark)>,
}

//! Changes that the assistant made in a draft, for the user to accept or reject. The design stays as it is until then.
//!
//! - `work`: what the changes come to: connections, checks and copper, before and after
//! - `showing`: having a look at them on the board and the sheets, as a step that is taken back again
//! - `marks`: what is drawn round the changes
//! - `deciding`: accepting and rejecting them
//! - `card`: the card in the Assistant panel, and the switch over the drawings

mod card;
mod deciding;
mod marks;
mod showing;
mod work;

use std::sync::Arc;

use ecad_edit::{Command, History, schematic};
use ecad_model::Schematic;
use ecad_render::Mark;

pub(crate) use showing::{STEP, TRYING};
pub(crate) use work::{Count, Offer, State};
use work::{Figures, Working};

use crate::{design::Design, workspace::Selection};

/// What there is to decide on.
#[derive(Default)]
pub(crate) struct Proposals {
    open: Option<Proposal>,
    /// The checks of one that is on its way.
    _working: Option<Working>,
}

/// Changes to the design that wait for the user.
struct Proposal {
    /// What each change came to, in a sentence.
    said: Vec<String>,
    commands: Vec<Command>,
    /// The schematic with the changes, if any are to it.
    sheets: Option<Schematic>,
    /// The states of the board and the schematic they are for, as the histories count them. `None` if those were gone
    /// when they came.
    state: Option<(u64, u64)>,
    /// The design as it is and with the changes, or why that can't be said. `None` until it is worked out.
    figures: Option<Result<[Figures; 2], String>>,
    /// The changes while they are on show.
    shown: Option<Shown>,
}

struct Shown {
    /// The design before, if there was no board and the changes begin one.
    without_board: Option<Arc<Design>>,
    /// All steps without the changes, to go back to.
    history: History,
    sheets: schematic::History,
    /// What was selected then.
    selection: Selection,
    marks: Vec<Mark>,
    /// Each with the use of a sheet it is on.
    sheet_marks: Vec<(usize, Mark)>,
}

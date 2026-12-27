//! Changes that the assistant made in a draft, for the user to accept or reject. The board stays as it is until then.
//!
//! - `work`: what the changes come to: connections, checks and copper, before and after
//! - `showing`: having a look at them on the board, as a step that is taken back again
//! - `deciding`: accepting and rejecting them
//! - `card`: the card in the Assistant panel, and the switch over the board

mod card;
mod deciding;
mod showing;
mod work;

use ecad_edit::{Command, History};
use ecad_render::Mark;

pub(crate) use showing::TRYING;
pub(crate) use work::{Count, Offer, State};
use work::{Figures, Working};

use crate::workspace::Selection;

/// What there is to decide on.
#[derive(Default)]
pub(crate) struct Proposals {
    open: Option<Proposal>,
    /// The checks of one that is on its way.
    _working: Option<Working>,
}

/// Changes to the board that wait for the user.
struct Proposal {
    /// What each change came to, in a sentence.
    said: Vec<String>,
    commands: Vec<Command>,
    /// The state of the board they are for, as the history counts them. `None` if it was gone when they came.
    state: Option<u64>,
    /// The board as it is and with the changes, or why that can't be said. `None` until it is worked out.
    figures: Option<Result<[Figures; 2], String>>,
    /// The changes while they are on show.
    shown: Option<Shown>,
}

struct Shown {
    /// All steps of the board without the changes, to go back to.
    history: History,
    /// What was selected then.
    selection: Selection,
    marks: Vec<Mark>,
}

//! Placing parts by what the circuit needs of them: those that are selected, those beside the board, or all. What that
//! means is up to `ecad_actions`; this holds what is chosen for it, and `popover` shows it.

mod popover;

use ecad_actions::{Action, Placing, Which};
use ecad_model::{MM, Nm};
use gpui::{Context, Window};

use crate::{overlays::Popover, workspace::Workspace};

/// The bounds of the room between parts, as the action has them.
const ROOM: std::ops::RangeInclusive<Nm> = 0..=20 * MM;

/// Which parts are placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scope {
    Selected,
    #[default]
    Beside,
    All,
}

/// What is chosen for placing parts.
#[derive(Default)]
pub(crate) struct Autoplacing {
    pub scope: Scope,
    /// Between parts, beyond what the rules ask for.
    pub room: Nm,
    /// Takes the first layout, without comparing several by how they route.
    pub first_only: bool,
}

impl Autoplacing {
    pub(crate) fn set_room(&mut self, room: Nm) -> Result<(), &'static str> {
        if !ROOM.contains(&room) {
            return Err("The room between parts must be 0 to 20 mm.");
        }
        self.room = room;
        Ok(())
    }
}

impl Workspace {
    /// Opens the choices for placing parts.
    pub(crate) fn ask_to_autoplace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_act() {
            return self.flash(why, cx);
        }
        self.autoplacing.scope = match self.parts_to_place().is_empty() {
            true => Scope::Beside,
            false => Scope::Selected,
        };
        self.follow_layout_needs(cx);
        self.open_popover(Popover::Autoplace, None, window, cx);
    }

    /// Places the chosen parts.
    pub(crate) fn autoplace(&mut self, cx: &mut Context<Self>) {
        let which = match self.autoplacing.scope {
            Scope::Selected => Which::Parts(self.parts_to_place()),
            Scope::Beside => Which::Outside,
            Scope::All => Which::All,
        };
        let spacing = self.autoplacing.room;
        let compares = !self.autoplacing.first_only;
        self.act(
            Action::PlaceParts(Placing {
                which,
                spacing,
                compares,
            }),
            cx,
        );
    }
}

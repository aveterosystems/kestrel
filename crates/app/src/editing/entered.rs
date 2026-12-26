//! Undo and redo straight after Enter in a box: they are about the design, as nothing has been typed since.

use gpui::{Context, Entity, FocusHandle, Focusable, SharedString, Window};
use gpui_base::input::InputState;

use crate::workspace::Workspace;

/// The box that has just changed the design, and what was in it then.
pub(crate) struct Entered(FocusHandle, SharedString);

impl Workspace {
    /// Enter was pressed in a box. `versions` are those of the design before that.
    pub(super) fn entered_in(&mut self, state: &Entity<InputState>, versions: [Option<u64>; 4], cx: &Context<Self>) {
        let focus = state.focus_handle(cx);
        // Enter once more changes nothing, and it is still straight after the change.
        let again = self.entered.as_ref().is_some_and(|entered| entered.0 == focus);
        if again || self.versions() != versions {
            self.entered = Some(Entered(focus, state.read(cx).value()));
        }
    }

    /// Something was put in a box. Enter itself can be told of as that, with the words as they were.
    pub(super) fn typed_in(&mut self, state: &Entity<InputState>, cx: &Context<Self>) {
        self.entered.take_if(|entered| entered.1 != state.read(cx).value());
    }

    /// Changes with every step made in the design, or in the symbol or footprint that is open.
    pub(super) fn versions(&self) -> [Option<u64>; 4] {
        [
            Some(self.editing.history().version()),
            Some(self.drafting.history().version()),
            self.footprint.open.as_ref().map(|open| open.history.version()),
            self.symbol.open.as_ref().map(|open| open.history.version()),
        ]
    }

    /// Gives undo or redo, on its way to the text in a box, to the design when that box has just been entered.
    pub(crate) fn step_after_enter(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .entered
            .as_ref()
            .is_some_and(|entered| entered.0.is_focused(window))
        {
            cx.stop_propagation();
            self.run(id, window, cx);
        }
    }
}

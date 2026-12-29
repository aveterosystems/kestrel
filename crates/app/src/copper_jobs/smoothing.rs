//! Laying tracks anew without needless corners: the selected ones, all of the selected net, or those of the whole board.

use ecad_actions::Action;
use ecad_edit::{Change, Item};
use gpui::Context;

use crate::workspace::{Selection, Workspace};

impl Workspace {
    /// Why the command for it can't run now.
    pub(crate) fn why_not_smooth(&self) -> Option<String> {
        if self.design.board.tracks.is_empty() {
            return Some("No tracks to smooth.".into());
        }
        let has_none = self.selection.len() > 0 && self.chosen_tracks().is_empty();
        let which = "Select tracks or a net, or nothing for the whole board.";
        has_none.then(|| which.to_owned()).or_else(|| self.why_not_act())
    }

    pub(super) fn smooth_chosen_tracks(&mut self, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_smooth() {
            return self.flash(why, cx);
        }
        let mut tracks = self.chosen_tracks();
        if tracks.is_empty() {
            tracks = (0..self.design.board.tracks.len() as u32).collect();
        }
        self.act(Action::SmoothTracks { tracks }, cx);
    }

    /// Selects what came in place of selected tracks. A net stays selected, and so does nothing.
    pub(crate) fn select_smoothed(&mut self, before: Selection, change: &Change, cx: &mut Context<Self>) {
        if before.things().is_empty() {
            return self.select(before, false, cx);
        }
        let still = before.things().into_iter().filter_map(|item| change.follow(item));
        let new = change.added.iter().filter(|item| matches!(item, Item::Track(_)));
        let mut items: Vec<Item> = still.chain(new.copied()).collect();
        items.sort_unstable();
        items.dedup();
        self.select(Selection::of(items), false, cx);
    }
}

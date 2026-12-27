//! Rounding the corners between the selected tracks, and typing another radius for the arcs in them.

use ecad_actions::{Action, words::counted};
use ecad_edit::{Change, Item};
use ecad_model::TrackShape;
use ecad_route::round_corners;
use gpui::Context;

use crate::{
    editing::amount,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// Why the command for it can't run now.
    pub(crate) fn why_not_round_corners(&self) -> Option<String> {
        let least = "Select the tracks on both sides of a corner, or a net.";
        (self.chosen_tracks().len() < 2)
            .then(|| least.to_owned())
            .or_else(|| self.why_not_act())
    }

    pub(super) fn round_selected_corners(&mut self, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_round_corners() {
            return self.flash(why, cx);
        }
        let tracks = self.chosen_tracks();
        self.act(Action::RoundCorners { tracks, radius: None }, cx);
    }

    /// The selected tracks, or all of the selected net.
    pub(super) fn chosen_tracks(&self) -> Vec<u32> {
        if let Selection::Net(net) = self.selection {
            let tracks = self.design.board.tracks.iter().zip(0..);
            return tracks.filter(|(track, _)| track.net == net).map(|(_, n)| n).collect();
        }
        let things = self.selection.things();
        let tracks = things.iter().filter_map(|item| match item {
            Item::Track(n) => Some(*n),
            _ => None,
        });
        tracks.collect()
    }

    /// Gives the arcs among some things the radius that was typed. Those without room for it stay as they are.
    pub(crate) fn radius_typed(&mut self, typed: &str, items: &[Item], cx: &mut Context<Self>) -> Result<(), String> {
        let radius = amount::length(typed, self.unit())?;
        if radius < 0 {
            return Err("Radius can't be negative.".into());
        }
        let arcs: Vec<Item> = items.iter().filter(|item| is_arc(self, **item)).copied().collect();
        if arcs.iter().any(|arc| arc.is_locked(&self.design.board)) {
            return Err("Unlock it first.".into());
        }
        // It is ready as long as a track is selected, but for a moment after an edit.
        let world = self.ready_world(cx).ok_or("The board isn't ready yet. Try again.")?;
        let numbers = arcs.iter().filter_map(|arc| match arc {
            Item::Track(n) => Some(*n),
            _ => None,
        });
        let reshaped = round_corners(&world, &numbers.collect::<Vec<_>>(), Some(radius));
        let command = reshaped.command.ok_or("No room for this radius.")?;
        if let Some(change) = self.edit(&command, cx) {
            self.select_new_arcs(&change, cx);
        }
        if reshaped.without_room > 0 {
            self.flash(format!("{} had no room.", counted(reshaped.without_room, "arc")), cx);
        }
        Ok(())
    }

    /// Selects the arcs that a change has made, so that their radius can be typed next.
    pub(crate) fn select_new_arcs(&mut self, change: &Change, cx: &mut Context<Self>) {
        let arcs = change.added.iter().filter(|item| is_arc(self, **item));
        let arcs: Vec<Item> = arcs.copied().collect();
        if !arcs.is_empty() {
            self.select(Selection::of(arcs), false, cx);
        }
    }
}

fn is_arc(this: &Workspace, item: Item) -> bool {
    let Item::Track(n) = item else { return false };
    let track = this.design.board.tracks.get(n as usize);
    track.is_some_and(|track| matches!(track.shape, TrackShape::Arc(_)))
}

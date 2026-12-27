//! Adding teardrops to pads and vias, or removing them.

use ecad_edit::{Command, Item, New};
use ecad_model::{Board, TeardropSetup};
use ecad_route::{add_teardrops, remove_teardrops};
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, words::counted};

pub(crate) const ADD: Kind = Kind {
    name: "add_teardrops",
    about: "Adds teardrops where tracks run out of pads and vias, over the whole board and as the board is set up for \
            them. Do it last, as routing again moves the tracks.",
    takes: || json!({}),
    needs: &[],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "teardrops",
    needs_board: true,
    read: |given: &Given| {
        Ok(Action::AddTeardrops {
            on: None,
            setup: given.settings.teardrops,
        })
    },
};

pub(crate) const REMOVE: Kind = Kind {
    name: "remove_teardrops",
    about: "Removes all teardrops, such as before routing again.",
    takes: || json!({}),
    needs: &[],
    verbs: ("Removing", "Removed", "Couldn't remove"),
    object: "teardrops",
    needs_board: true,
    read: |_| Ok(Action::RemoveTeardrops { on: None }),
};

pub(crate) fn add(on: Option<&[Item]>, setup: &TeardropSetup, run: &Run) -> Result<Done, String> {
    let done = add_teardrops(run.world.board(), on, setup);
    if done.added == 0 && done.removed == 0 {
        return Err("No pads or vias here need teardrops.".into());
    }
    if is_there(run.world.board(), &done.command) {
        return Err("The teardrops here are up to date already.".into());
    }
    let said = format!("Added {}.", counted(done.added, "teardrop"));
    Ok(Done::new([done.command], said))
}

pub(crate) fn remove(on: Option<&[Item]>, run: &Run) -> Result<Done, String> {
    let done = remove_teardrops(run.world.board(), on);
    if done.added == 0 && done.removed == 0 {
        return Err("No teardrops here.".into());
    }
    let said = format!("Removed {}.", counted(done.removed, "teardrop"));
    Ok(Done::new([done.command], said))
}

/// Whether it would only put the same teardrops in place of those that are there.
fn is_there(board: &Board, command: &Command) -> bool {
    let Command::Teardrops { set, remove, add, .. } = command else {
        return false;
    };
    let old = |item: &Item| match item {
        Item::Zone(n) => board.zones.get(*n as usize),
        _ => None,
    };
    let old: Vec<_> = remove.iter().filter_map(old).collect();
    let is_old = |new: &New| match new {
        New::Zone(new) => old
            .iter()
            .any(|old| old.layers == new.layers && old.outline == new.outline),
        _ => false,
    };
    set.is_empty() && remove.len() == add.len() && add.iter().all(is_old)
}

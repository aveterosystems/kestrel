//! Adding teardrops to pads and vias, or removing them.

use ecad_edit::Item;
use ecad_model::TeardropSetup;
use ecad_route::{add_teardrops, remove_teardrops};
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, words::counted};

pub(crate) const ADD: Kind = Kind {
    name: "add_teardrops",
    about: "Adds teardrops where tracks run out of pads and vias, over the whole board and as the board is set up for \
            them. Do it last, as routing again moves the tracks.",
    takes: || json!({}),
    needs: &[],
    verbs: ("Adding", "Added"),
    object: "teardrops",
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
    verbs: ("Removing", "Removed"),
    object: "teardrops",
    read: |_| Ok(Action::RemoveTeardrops { on: None }),
};

pub(crate) fn add(on: Option<&[Item]>, setup: &TeardropSetup, run: &Run) -> Result<Done, String> {
    let done = add_teardrops(run.world.board(), on, setup);
    if done.added == 0 && done.removed == 0 {
        return Err("No pads or vias here need teardrops.".into());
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

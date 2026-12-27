//! Taking away what is spare of tracks and vias.

use ecad_route::{Tidying, tidy_tracks};
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, words::counted};

pub(crate) const KIND: Kind = Kind {
    name: "tidy_tracks",
    about: "Removes duplicate and zero-length tracks and spare vias, and joins tracks that go on in a line. With \
            dangling it also removes tracks that end nowhere, such as those left behind when a part moved.",
    takes: || json!({ "dangling": { "type": "boolean", "description": "Also remove tracks with a loose end." } }),
    needs: &[],
    verbs: ("Tidying", "Tidied", "Couldn't tidy"),
    object: "tracks",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let usual = Tidying::default();
    Ok(Action::Tidy(Tidying {
        dangling: given.is_on("dangling", usual.dangling)?,
        ..usual
    }))
}

pub(crate) fn run(what: Tidying, run: &Run) -> Result<Done, String> {
    let tidy = tidy_tracks(run.world.board(), what);
    if tidy.command.is_none() {
        return Err("Nothing to tidy.".into());
    }
    let said = format!("Tidied: {}.", counted(tidy.done.len(), "change"));
    Ok(Done::new(tidy.command, said))
}

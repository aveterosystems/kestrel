//! Placing the names of parts on the silkscreen.

use ecad_edit::Command;
use ecad_place::{Names, place_names};
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    names,
    words::{counted, listed},
};

pub(crate) const KIND: Kind = Kind {
    name: "place_names",
    about: "Puts the names of parts, the references on the silkscreen, next to their parts and clear of pads, holes, \
            the board edge, other silkscreen and each other. Names that are fine stay. Do it after the parts are \
            placed. Without parts it does all but those of locked parts.",
    takes: || {
        json!({ "parts": { "type": "array", "items": { "type": "string" },
            "description": "References, such as U3. Leave out for all parts." } })
    },
    needs: &[],
    verbs: ("Placing", "Placed", "Couldn't place"),
    object: "names",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let parts = given.names("parts")?;
    let parts: Result<Vec<u32>, String> = parts
        .into_iter()
        .map(|name| names::part(given.board, name).map(|part| part as u32))
        .collect();
    let parts = parts?;
    let is_all = given.given["parts"].is_null();
    if parts.is_empty() && !is_all {
        return Err("parts is empty. Leave it out to place all names.".into());
    }
    Ok(Action::PlaceNames((!is_all).then_some(parts)))
}

pub(crate) fn run(parts: Option<&[u32]>, run: &Run) -> Result<Done, String> {
    let stopped = || "Stopped. Nothing was changed.".to_owned();
    let watch = run.watch;
    let names = place_names(run.world.rules(), parts, &|| !watch.is_stopped()).ok_or_else(stopped)?;
    let board = run.world.board();
    let listed_parts = |parts: &[u32]| {
        let mut all: Vec<&str> = parts
            .iter()
            .map(|&part| board.footprints[part as usize].reference())
            .collect();
        all.sort_by(|a, b| names::by_name(a, b));
        listed(all, 5)
    };
    let mut left = Vec::new();
    if !names.unclear.is_empty() {
        left.push(format!("No clear place: {}", listed_parts(&names.unclear)));
    }
    if !names.locked.is_empty() {
        left.push(format!("Locked: {}", listed_parts(&names.locked)));
    }
    if names.places.is_empty() {
        return Err(nothing(&names, &left));
    }
    let placed = format!("Placed {}", counted(names.places.len(), "name"));
    let said = format!("{}.", [&[placed], &left[..]].concat().join(". "));
    Ok(Done::new([Command::PlaceNames(names.places)], said))
}

/// Why no name moved.
fn nothing(names: &Names, left: &[String]) -> String {
    match (names.looked_at, left) {
        (0, []) => "No names to place. They're hidden, locked or not on the silkscreen.".into(),
        (_, []) => "The names are clear already.".into(),
        _ => format!("Nothing to improve. {}.", left.join(". ")),
    }
}

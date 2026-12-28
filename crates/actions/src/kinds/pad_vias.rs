//! A via for each pad whose net has a copper area on another layer, and a grid of them in the pads under chips.

use ecad_edit::{Command, Laying, New};
use ecad_model::NetId;
use ecad_route::pad_vias;
use ecad_rules::shape;
use serde_json::json;

use crate::{
    Action, Done, Kind, Place, Run,
    kinds::{rows::with_islands, spokes},
    words::{counted, listed},
};

pub(crate) const KIND: Kind = Kind {
    name: "add_pad_vias",
    about: "Gives each surface-mount pad a via of its own, right beside it, to the copper area of its net on another \
            layer, and a pad under a chip a grid of vias for its heat, which mends \"No thermal vias in exposed pad\". \
            A pad with a via within 1 mm is left. Do it once tracks and areas are there. It names pads with no room.",
    takes: || {
        json!({ "nets": { "type": "array", "items": { "type": "string" },
            "description": "Default all with an area on another layer than the pad." } })
    },
    needs: &[],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "vias at pads",
    needs_board: true,
    read: |given| {
        Ok(Action::AddPadVias {
            nets: given.nets("nets")?,
        })
    },
};

/// How many pads without room are named in what is said.
const NAMED: usize = 5;
const STOPPED: &str = "Stopped. Nothing was changed.";

pub(crate) fn run(nets: &[NetId], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let filled = run.world.filled(board, run.watch.stop).ok_or(STOPPED)?;
    let world = with_islands(&Run { world: &filled, ..*run })?;
    let done = pad_vias(&world, nets);
    let name = |&(part, pad): &(u32, u32)| {
        let part = board.footprints.get(part as usize)?;
        let pad = part.pads.get(pad as usize)?;
        Some((
            format!("{}.{}", part.reference(), pad.number),
            shape::pad_centre(pad, &part.place),
        ))
    };
    let no_room: Vec<(String, _)> = done.no_room.iter().filter_map(name).collect();
    let places: Vec<Place> = no_room
        .iter()
        .map(|(pad, at)| Place::new(format!("{pad}: no room for a via"), *at, None))
        .collect();
    let mut said = match (done.laid.vias.len(), places.is_empty()) {
        (0, true) => "Every pad with an area on another layer has a via of its own.".to_owned(),
        (0, false) => "No vias added.".to_owned(),
        (vias, _) => format!("Added {} at {}", counted(vias, "via"), counted(done.given.len(), "pad")),
    };
    if done.under > 0 {
        said += &format!(", {} of them under chips", done.under);
    }
    if !done.laid.vias.is_empty() {
        said += ".";
    }
    if !places.is_empty() {
        said += &format!(" No room at {}.", listed(no_room.iter().map(|(pad, _)| pad), NAMED));
    }
    // On a full board there are hundreds, and a line for each says no more.
    let all: Vec<&str> = no_room.iter().map(|(pad, _)| pad.as_str()).collect();
    let left = match all.len() {
        0..=NAMED => Vec::new(),
        _ => vec![format!("No room for a via at {}", all.join(", "))],
    };
    if done.laid.vias.is_empty() {
        return Ok(Done {
            left,
            places,
            ..Done::new([], said)
        });
    }
    // The new vias may have taken the place of spokes.
    let (tracks, vias) = spokes::after(&done.laid, run).ok_or(STOPPED)?.since(board);
    let add = tracks.into_iter().map(New::Track).chain(vias.into_iter().map(New::Via));
    let command = Command::Route {
        what: Laying::PadVias,
        remove: Vec::new(),
        add: add.collect(),
    };
    Ok(Done {
        left,
        places,
        ..Done::new([command], said)
    })
}

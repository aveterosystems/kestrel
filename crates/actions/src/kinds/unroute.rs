//! Taking away the tracks and vias of nets.

use ecad_edit::{Command, Item};
use ecad_model::{Board, NetId};
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, names::of_nets, words::counted};

pub(crate) const KIND: Kind = Kind {
    name: "unroute",
    about: "Removes the tracks and vias of nets, to route them again another way or to make room. Locked ones stay, \
            and so do copper areas.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" }, "description": "Net names. \"*\" for every net." },
        })
    },
    needs: &["nets"],
    verbs: ("Unrouting", "Unrouted", "Couldn't unroute"),
    object: "nets",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let nets = match given.names("nets")?[..] {
        ["*"] => (1..given.board.nets.len()).map(|n| NetId(n as _)).collect(),
        _ => given.nets("nets")?,
    };
    Ok(Action::Unroute { nets })
}

pub(crate) fn run(nets: &[NetId], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let (tracks, vias) = laid(board, nets);
    if tracks.is_empty() && vias.is_empty() {
        return Err("Those nets have no tracks or vias, or they are locked.".into());
    }
    let gone = [(tracks.len(), "track"), (vias.len(), "via")];
    let gone = gone.into_iter().filter(|(count, _)| *count > 0);
    let gone: Vec<String> = gone.map(|(count, one)| counted(count, one)).collect();
    let said = format!("Removed {}{}.", gone.join(" and "), of_nets(board, nets));
    let items = tracks.into_iter().chain(vias).collect();
    Ok(Done::new([Command::Delete { items }], said))
}

/// The tracks and the vias of nets that aren't locked.
fn laid(board: &Board, nets: &[NetId]) -> (Vec<Item>, Vec<Item>) {
    let is_free = |item: &Item| !item.is_locked(board);
    let tracks = board
        .tracks
        .iter()
        .zip(0..)
        .filter(|(track, _)| nets.contains(&track.net));
    let vias = board.vias.iter().zip(0..).filter(|(via, _)| nets.contains(&via.net));
    (
        tracks.map(|(_, n)| Item::Track(n)).filter(is_free).collect(),
        vias.map(|(_, n)| Item::Via(n)).filter(is_free).collect(),
    )
}

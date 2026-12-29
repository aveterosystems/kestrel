//! Working out places for parts by what the circuit needs.
//!
//! - `wishes`: the needs of the circuit as the placer takes them
//! - `facing`: which way a connector looks out of the board
//! - `legends`: room beside a connector for what is on its pins
//! - `effect`: what moving parts by hand did to the layout
//! - `left_behind`: the tracks that moved parts leave

mod blocks;
mod effect;
mod facing;
mod left_behind;
mod legends;
#[cfg(test)]
mod tests;
mod wishes;

use std::sync::atomic::Ordering;

use ecad_model::{Board, Nm};
use ecad_needs::judge;
use ecad_place::{AT_EDGE, Layout, Need as Wanted, Progress, Request, Which, Wish, place};
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    names,
    needs::{is_missed, needs_of, short, without_limit},
    words::{counted, mm},
};
pub(crate) use effect::effect;
pub(crate) use facing::facing;
pub(crate) use left_behind::left_behind;
use wishes::wishes;

/// Which parts to place, and how close.
#[derive(Clone, Debug, PartialEq)]
pub struct Placing {
    pub which: Which,
    pub spacing: Nm,
}

pub(crate) const KIND: Kind = Kind {
    name: "place_parts",
    about: "Works out places for parts by the list of read_layout_needs, with short nets and few crossings, and says \
        which needs aren't met. Needs an outline. Without parts it places those beside the board. The others \
            stay, so first put connectors and holes with a fixed place there with move_parts.",
    takes: || {
        json!({
            "parts": { "type": "array", "items": { "type": "string" }, "description": "References. \"*\" places all again but locked ones, holes and connectors on the board." },
            "spacing_mm": { "type": "number", "description": "Extra room between parts." },
        })
    },
    needs: &[],
    verbs: ("Placing", "Placed", "Couldn't place"),
    object: "parts",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let which = match given.names("parts")?[..] {
        [] => Which::Outside,
        ["*"] => Which::All,
        ref some => {
            let parts: Result<Vec<u32>, String> = some
                .iter()
                .map(|name| Ok(names::part(given.board, name)? as u32))
                .collect();
            Which::Parts(parts?)
        }
    };
    Ok(Action::PlaceParts(Placing {
        which,
        spacing: given.length("spacing_mm", 0, 0.0..=20.0)?,
    }))
}

pub(crate) fn run(placing: &Placing, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let needs = needs_of(board, run.schematic);
    let mut wishes = wishes(board, &needs);
    wishes.extend(legends::room(board, run.schematic));
    wishes.extend(blocks::blocks(board, run.schematic, &wishes));
    let request = Request {
        which: placing.which.clone(),
        wishes: wishes.clone(),
        spacing: placing.spacing,
        // Whoever names a connector wants it placed.
        keep_connectors: !matches!(placing.which, Which::Parts(_)),
        layouts: 1,
        ..Request::new(run.world.rules())
    };
    let watch = run.watch;
    let tell = move |done: f32| watch.tell(format!("{:.0}%", done * 100.));
    let show = |layout: &Layout| {
        if let Ok(edited) = layout.command().on(board) {
            watch.show(edited.board);
        }
    };
    let progress = Progress::followed(run.watch.stop, &tell).showing(&show);
    let layouts = place(&request, &progress).map_err(|why| match why {
        ecad_place::Error::NothingToMove if placing.which == Which::Outside => {
            "No parts off the board. Choose the ones to place again.".to_owned()
        }
        why => why.to_string(),
    })?;
    if run.watch.stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
        return Err("Stopped.".into());
    }
    let best = layouts.first().ok_or("There is no place for these parts.")?;
    let command = best.command();
    let after = command.on(board).map_err(|why| why.to_string())?.board;
    let judged = judge(&after, &needs);
    let missed = || needs.iter().zip(&judged).filter(|(_, judged)| is_missed(judged));
    let short_of_edge = short_of_edge(best, &wishes, board);
    let mut said = said(best);
    if !short_of_edge.is_empty() {
        said += &format!(
            " No room at the board edge for {}. If old tracks or parts are in the way there, move them and place again.",
            short_of_edge.join(", ")
        );
    }
    if !needs.is_empty() {
        said += &format!(" Layout needs: {}, {} not met.", needs.len(), missed().count());
        said.extend(without_limit(&after, &needs, &judged).map(|open| format!(" {open}")));
    }
    let placed: Vec<usize> = best.places.iter().map(|place| place.part as usize).collect();
    let mut commands = vec![command];
    said += &left_behind(run, &mut commands, &placed)?;
    Ok(Done {
        left: missed()
            .map(|(need, judged)| short(&after, need, judged))
            .chain(
                short_of_edge
                    .iter()
                    .map(|part| format!("No room at the board edge for {part}")),
            )
            .collect(),
        ..Done::new(commands, said)
    })
}

/// The parts placed now that are not at the edge they belong at, or face away from it. No source says how far in a
/// connector may be, so its need has no limit to miss.
fn short_of_edge(layout: &Layout, wishes: &[Wish], board: &Board) -> Vec<String> {
    let is_placed = |part: u32| layout.places.iter().any(|place| place.part == part);
    let far = layout.measures.wishes.iter().filter(|met| met.off > AT_EDGE);
    far.filter_map(|met| match wishes[met.wish].need {
        Wanted::Edge { part, .. } if is_placed(part) => Some(board.footprints[part as usize].reference().to_owned()),
        _ => None,
    })
    .collect()
}

fn said(layout: &Layout) -> String {
    let measures = &layout.measures;
    let mut said = format!(
        "Placed {}. Estimated tracks {}, {}. The busiest part of the board needs {:.0}% of its room for tracks.",
        counted(layout.places.len(), "part"),
        mm(measures.wire_length / 1_000_000 * 1_000_000),
        counted(measures.crossings, "crossing"),
        measures.crowding * 100.0,
    );
    if measures.overlaps > 0 {
        said += &format!(" Overlapping or off the board: {}.", counted(measures.overlaps, "part"));
    }
    said
}

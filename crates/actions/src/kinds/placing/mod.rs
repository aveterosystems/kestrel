//! Working out places for parts by what the circuit needs.
//!
//! - `wishes`: the needs of the circuit as the placer takes them
//! - `facing`: which way a connector looks out of the board

mod facing;
#[cfg(test)]
mod tests;
mod wishes;

use std::sync::atomic::Ordering;

use ecad_model::Nm;
use ecad_needs::judge;
use ecad_place::{Layout, Progress, Request, Which, place};
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    names,
    needs::{is_missed, needs_of, short},
    words::{counted, mm},
};
pub(crate) use facing::facing;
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
        which needs aren't met. Needs an outline. Without parts it places those beside the board. The others stay, so \
        first put those with a fixed place there with move_parts, such as a connector or a mounting hole.",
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
    let request = Request {
        which: placing.which.clone(),
        wishes: wishes(board, &needs),
        spacing: placing.spacing,
        // Whoever names a connector wants it placed.
        keep_connectors: !matches!(placing.which, Which::Parts(_)),
        layouts: 1,
        ..Request::new(run.world.rules())
    };
    let watch = run.watch;
    let tell = move |done: f32| watch.tell(format!("{:.0}%", done * 100.));
    let layouts = place(&request, &Progress::followed(run.watch.stop, &tell)).map_err(|why| match why {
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
    let judged: Vec<_> = needs.iter().zip(judge(&after, &needs)).collect();
    let missed = || judged.iter().filter(|(_, judged)| is_missed(judged));
    let mut said = said(best);
    if !needs.is_empty() {
        said += &format!(" Layout needs: {}, {} not met.", needs.len(), missed().count());
    }
    Ok(Done {
        left: missed().map(|(need, judged)| short(&after, need, judged)).collect(),
        ..Done::new([command], said)
    })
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

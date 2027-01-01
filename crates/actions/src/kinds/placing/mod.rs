//! Working out places for parts by what the circuit needs.
//!
//! - `wishes`: the needs of the circuit as the placer takes them
//! - `easiest`: which of several layouts to take, by a short go of the router at each
//! - `facing`: which way a connector looks out of the board
//! - `fronts`: small parts that belong in front of the pins of a connector
//! - `lanes`: the free ways that differential pairs need
//! - `ranks`: the lines that chips of one kind stand in
//! - `middle`: the main chip in the middle of the board
//! - `banks`: capacitors in parallel that stand in a row
//! - `one_area`: the pads of each supply turned towards each other
//! - `legends`: room beside a connector for what is on its pins
//! - `effect`: what moving parts by hand did to the layout
//! - `left_behind`: the tracks that moved parts leave

mod banks;
mod blocks;
mod easiest;
mod effect;
mod facing;
mod fronts;
mod lanes;
mod left_behind;
mod legends;
mod middle;
mod one_area;
mod ranks;
#[cfg(test)]
mod tests;
pub(crate) mod wishes;

use ecad_model::{Board, Nm};
use ecad_needs::judge;
use ecad_place::{AT_EDGE, Layout, Need as Wanted, Progress, Request, Which, Wish, place};
use serde_json::json;

use super::route_nets::carrying;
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
    /// Whether the router has a short go at several layouts, and the easiest to route is taken. Not for named parts.
    pub compares: bool,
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
            "compare": { "type": "boolean", "description": "Default true: takes the easiest to route of twelve layouts. False is quicker. Not for named parts." },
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
        compares: given.is_on("compare", true)?,
    }))
}

pub(crate) fn run(placing: &Placing, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let needs = needs_of(board, run.schematic);
    let mut wishes = wishes(board, &needs);
    wishes.extend(fronts::fronts(board, run.schematic, &needs));
    wishes.extend(lanes::lanes(run.world));
    wishes.extend(legends::room(board, run.schematic));
    wishes.extend(blocks::blocks(board, run.schematic, &wishes));
    wishes.extend(blocks::modules(board, run.schematic, &needs, &wishes));
    wishes.extend(ranks::ranks(board, &wishes));
    wishes.extend(banks::banks(board, &wishes));
    wishes.extend(one_area::one_area(board, &carrying(run)));
    let compares = placing.compares && !matches!(placing.which, Which::Parts(_));
    let mut request = Request {
        which: placing.which.clone(),
        wishes: wishes.clone(),
        spacing: placing.spacing,
        // Whoever names a connector wants it placed.
        keep_connectors: !matches!(placing.which, Which::Parts(_)),
        layouts: if compares { easiest::OF_EACH } else { 1 },
        ..Request::new(run.world.rules())
    };
    let mut found = search(&request, run, 0);
    // Rows in front of connectors take more room than the same parts by themselves, and so do whole modules. A full board
    // may not have it, and then the next search doesn't ask for it again.
    let looser = [without_rows(&request), without_modules(&request)];
    let looser = [looser[0].clone(), looser[1].clone(), without_modules(&looser[0])];
    for looser in looser {
        if found.is_err() && !run.watch.is_stopped() && looser.wishes != request.wishes {
            found = search(&looser, run, 0);
            request = looser;
        }
    }
    let mut found = found?;
    let loose = without_modules(&request);
    let missed = |layout: &Layout| {
        let edited = layout.command().on(board);
        edited.map_or(0, |edited| {
            judge(&edited.board, &needs).iter().filter(|one| is_missed(one)).count()
        })
    };
    let best = &match compares {
        true => {
            // Whole modules look better, and are worth no connection that stays open.
            let another = |n: usize, is_open: bool| {
                let is_last = n + 1 == easiest::SEARCHES;
                search(if is_open && is_last { &loose } else { &request }, run, n).unwrap_or_default()
            };
            easiest::easiest(found, run, missed, another).ok_or("Stopped.")?
        }
        false => found.swap_remove(0),
    };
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

/// The same with the parts of each module by themselves. Modules come last among the wishes, so the others keep their
/// places.
fn without_modules<'a>(request: &Request<'a>) -> Request<'a> {
    let mut request = request.clone();
    request.wishes.retain(|wish| !matches!(wish.need, Wanted::Module(_)));
    request
}

/// The same with nothing in front of connectors.
fn without_rows<'a>(request: &Request<'a>) -> Request<'a> {
    let mut request = request.clone();
    for wish in &mut request.wishes {
        if let Wanted::InFront { rows, .. } = &mut wish.need {
            rows.clear();
        }
    }
    request
}

/// The layouts of one search, at least one, with the best first. Each `n` gives others.
fn search(request: &Request, run: &Run, n: usize) -> Result<Vec<Layout>, String> {
    // The placer calls these from many threads, and the rest of `run` is for one.
    let (world, watch) = (run.world, run.watch);
    let tell = |done: f32| {
        let done = format!("{:.0}%", done * 100.);
        watch.tell(match n {
            0 => done,
            n => format!("search {} of {}, {done}", n + 1, easiest::SEARCHES),
        });
    };
    let show = |layout: &Layout| {
        if let Ok(edited) = layout.command().on(world.board()) {
            watch.show(edited.board);
        }
    };
    let progress = Progress::followed(watch.stop, &tell).showing(&show);
    let request = Request {
        seed: request.seed + n as u64,
        ..request.clone()
    };
    let layouts = place(&request, &progress).map_err(|why| match why {
        ecad_place::Error::NothingToMove if request.which == Which::Outside => {
            "No parts off the board. Choose the ones to place again.".to_owned()
        }
        why => why.to_string(),
    })?;
    if watch.is_stopped() {
        return Err("Stopped.".into());
    }
    match layouts.is_empty() {
        true => Err("There is no place for these parts.".into()),
        false => Ok(layouts),
    }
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

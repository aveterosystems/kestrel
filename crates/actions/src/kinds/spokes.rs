//! Adding the thermal spokes that pads in copper areas lack.

use std::sync::Arc;

use ecad_check::drc::{self, Kind as Fault, Limit};
use ecad_edit::{Command, Laying, New};
use ecad_model::{Severity, Track, Zone};
use ecad_route::{Starved, Watch, World, add_spokes};
use ecad_rules::ItemId;
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    ground::filled,
    words::{counted, listed},
};

pub(crate) const KIND: Kind = Kind {
    name: "add_thermal_spokes",
    about: "Adds the thermal spokes that pads in copper areas lack, as short tracks from the pad into the area, over the \
            whole board. It mends the finding \"Not enough thermal relief spokes\" (starved thermal). Do it once the \
            areas and tracks are there. The answer names each pad with no room for more spokes: move or unroute \
            what is beside those.",
    takes: || json!({}),
    needs: &[],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "thermal spokes",
    needs_board: true,
    read: |_| Ok(Action::AddSpokes),
};

const STOPPED: &str = "Stopped. Nothing was changed.";

pub(crate) fn run(run: &Run) -> Result<Done, String> {
    if !run.world.board().zones.iter().any(is_poured) {
        return Err("No copper areas on this board.".into());
    }
    let world = filled(run.world.rules(), run.world.board(), run.watch).ok_or(STOPPED)?;
    let starved = starved(&world);
    if starved.is_empty() {
        return Err("No pads lack thermal spokes.".into());
    }
    let (tracks, left) = join(&world, &starved, run.watch).ok_or(STOPPED)?;
    let left: Vec<String> = left.iter().filter_map(|pad| name(&world, pad)).collect();
    let no_room = format!(
        "No room for more at {}. Make room beside {}.",
        listed(&left, 3),
        if left.len() == 1 { "it" } else { "them" }
    );
    if tracks.is_empty() {
        return Err(no_room);
    }
    let mut said = format!("Added {}.", counted(tracks.len(), "thermal spoke"));
    if !left.is_empty() {
        said = format!("{said} {no_room}");
    }
    let command = Command::Route {
        what: Laying::Spokes,
        remove: Vec::new(),
        add: tracks.into_iter().map(New::Track).collect(),
    };
    let left = left.into_iter().map(|pad| format!("{pad}: no room for more spokes"));
    Ok(Done {
        left: left.collect(),
        ..Done::new([command], said)
    })
}

/// The tracks for the spokes that a step takes from pads or leaves them without, for the board after that step. `None`
/// when it was stopped.
pub(crate) fn after(command: &Command, run: &Run) -> Option<Vec<Track>> {
    let before = run.world;
    if !before.board().zones.iter().any(is_poured) {
        return Some(Vec::new());
    }
    let Ok(outcome) = command.on(before.board()) else {
        return Some(Vec::new());
    };
    let world = filled(before.rules(), &outcome.board, run.watch)?;
    let known = starved(before);
    let new: Vec<Starved> = starved(&world).into_iter().filter(|pad| !known.contains(pad)).collect();
    Some(join(&world, &new, run.watch)?.0)
}

fn is_poured(zone: &Arc<Zone>) -> bool {
    zone.keepout.is_none() && !zone.teardrop
}

/// The pads with too few spokes, by the design rule check. Those whose finding was accepted are left alone.
fn starved(world: &World) -> Vec<Starved> {
    let found = drc::find(world.rules(), Fault::StarvedThermal, &drc::Progress::default());
    let found = found
        .into_iter()
        .flatten()
        .filter(|one| one.severity != Severity::Excluded);
    let pads = found.filter_map(|one| {
        let ([ItemId::Pad(footprint, pad), ItemId::Zone(zone)], Some(Limit::AtLeast(least))) =
            (&one.items[..], one.wanted)
        else {
            return None;
        };
        Some(Starved {
            footprint: *footprint,
            pad: *pad,
            zone: *zone,
            layer: one.layer?,
            missing: usize::try_from(least - one.found?).ok()?,
        })
    });
    pads.collect()
}

/// The tracks that give pads the spokes they lack, and the pads that still lack some. Each is looked at again with its
/// tracks laid and the areas filled round them, and keeps none that didn't mend it. `None` when it was stopped.
fn join(world: &Arc<World>, pads: &[Starved], watch: Watch) -> Option<(Vec<Track>, Vec<Starved>)> {
    let spokes = add_spokes(world, pads);
    let mut left = spokes.left.clone();
    let mut board = world.board().clone();
    let tracks = || spokes.joined.iter().flat_map(|(_, tracks)| tracks).cloned();
    if tracks().next().is_none() {
        return Some((Vec::new(), left));
    }
    Arc::make_mut(&mut board.tracks).extend(tracks());
    let after = filled(world.rules(), &board, watch)?;
    let still = starved(&after);
    let place = |pad: &Starved| (pad.footprint, pad.pad, pad.zone, pad.layer);
    let is_mended = |pad: &Starved| still.iter().all(|other| place(other) != place(pad));
    let (mended, failed): (Vec<_>, Vec<_>) = spokes.joined.into_iter().partition(|(pad, _)| is_mended(pad));
    left.extend(failed.into_iter().map(|(pad, _)| pad));
    Some((mended.into_iter().flat_map(|(_, tracks)| tracks).collect(), left))
}

/// Such as "U1.2 on F.Cu", as a pad with a hole can lack them on one layer and have them on another.
fn name(world: &World, pad: &Starved) -> Option<String> {
    let board = world.board();
    let part = board.footprints.get(pad.footprint as usize)?;
    let layer = &board.layers.get(usize::from(pad.layer.0))?.name;
    let number = &part.pads.get(pad.pad as usize)?.number;
    Some(format!("{}.{number} on {layer}", part.reference()))
}

#[cfg(test)]
#[path = "../../../connect/tests/common/sketch.rs"]
mod sketch;

#[cfg(test)]
mod tests {
    use ecad_model::{Board, mm};

    use super::*;
    use crate::world_of;

    /// Two pads in an area of their net.
    fn board() -> Board {
        let corners = [(-5., -5.), (5., -5.), (5., 5.), (-5., 5.)];
        let area = Zone {
            outline: vec![corners.map(sketch::at).to_vec()],
            clearance: mm(0.2),
            min_width: mm(0.25),
            spoke_gap: mm(0.5),
            spoke_width: mm(0.5),
            ..sketch::zone(1, 0, &[])
        };
        let pads = [(0., 0.), (-3., 3.)].map(|place| sketch::pad(1, place));
        Board {
            zones: Arc::new(vec![Arc::new(area)]),
            footprints: Arc::new(vec![Arc::new(sketch::part((0., 0.), pads.to_vec()))]),
            ..sketch::board(1, 2)
        }
    }

    /// Lays tracks of the other net across three of the four spokes of the first pad.
    fn across() -> Command {
        let ends = [((0.9, -2.), (0.9, 2.)), ((-1.5, 0.9), (0.9, 0.9))];
        let tracks = ends.map(|(from, to)| New::Track(sketch::track(2, 0, from, to)));
        Command::Route {
            what: Laying::Nets,
            remove: Vec::new(),
            add: tracks.to_vec(),
        }
    }

    fn after(board: &Board, command: &Command) -> usize {
        let run = Run {
            world: &world_of(board, &Default::default()),
            schematic: &Default::default(),
            watch: Watch::default(),
            length: &crate::words::mm,
        };
        super::after(command, &run).unwrap().len()
    }

    #[test]
    fn what_a_step_takes_from_a_pad_is_made_up_for_and_no_more() {
        let filled = |board: &Board| filled(world_of(board, &Default::default()).rules(), board, Watch::default());
        let board = filled(&board()).unwrap().board().clone();
        assert_eq!(after(&board, &across()), 1);
        // A pad that lacked them before is not what was asked for.
        let starved = across().on(&board).unwrap().board;
        let starved = filled(&starved).unwrap().board().clone();
        let far = Command::Route {
            what: Laying::Nets,
            remove: Vec::new(),
            add: vec![New::Track(sketch::track(2, 0, (3., -3.), (4., -3.)))],
        };
        assert_eq!(after(&starved, &far), 0);
    }
}

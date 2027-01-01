//! Adding the thermal spokes that pads in copper areas lack.
//!
//! - `joining`: pins of chips and pads with a via of their own do without, which looks cleaner than a short track beside each
//! - `mending`: the other pads mended one after the other, with tracks moved out of the way where that is allowed

mod joining;
mod mending;

use std::sync::Arc;

use ecad_check::drc::{self, Kind as Fault, Limit};
use ecad_edit::{Command, Groups, Item, Laying, New};
use ecad_model::{Board, PadJoin, Severity, Zone};
use ecad_route::{Laid, Starved, World};
use ecad_rules::{ItemId, shape};
use serde_json::json;

pub(crate) use mending::Mended;
use mending::mend;

use crate::{
    Action, Done, Kind, Place, Run,
    names::of_nets,
    words::{counted, listed},
};

pub(crate) const KIND: Kind = Kind {
    name: "add_thermal_spokes",
    about: "Adds the thermal spokes that pads in copper areas lack, which mends \"Not enough thermal relief spokes\". \
            Pins of chips are joined solid, other pads with no room are named. Do it once areas and tracks \
            are there.",
    takes: || json!({ "move_tracks": { "type": "boolean", "description": "Default true: lays tracks in the way anew." } }),
    needs: &[],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "thermal spokes",
    needs_board: true,
    read: |given| {
        Ok(Action::AddSpokes {
            move_tracks: given.is_on("move_tracks", true)?,
        })
    },
};

const STOPPED: &str = "Stopped. Nothing was changed.";

pub(crate) fn run(move_tracks: bool, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    if !board.zones.iter().any(is_poured) {
        return Err("No copper areas on this board.".into());
    }
    let world = run.world.filled(board, run.watch.stop).ok_or(STOPPED)?;
    let starved = starved(&world);
    if starved.is_empty() {
        return Ok(Done::new([], "No pads lack thermal spokes.".into()));
    }
    let groups = Groups::on(board);
    let may_move = |item: Item| move_tracks && !groups.is_locked(item);
    let mended = mend(&world, &starved, may_move, run.watch).ok_or(STOPPED)?;
    let lacking = lacking(&mended);
    let no_room = format!(
        "No room for more at {}. Make room beside {}.",
        listed(lacking.iter().map(|pad| &pad.text), 3),
        if lacking.len() == 1 { "it" } else { "them" }
    );
    let places: Vec<Place> = lacking
        .into_iter()
        .map(|pad| Place {
            text: format!("{}: no room for more spokes", pad.text),
            ..pad
        })
        .collect();
    let left = places.iter().map(|place| place.text.clone()).collect();
    let mut said = Vec::new();
    if mended.mended > 0 {
        said.push(format!("Mended {}.", counted(mended.mended, "pad")));
    }
    if !mended.moved.is_empty() {
        said.push(format!("Moved tracks{} to make room.", of_nets(board, &mended.moved)));
    }
    let names = |how| pad_names(board, &joining::pads(&mended.joined, how));
    let (solid, by_via) = (names(PadJoin::Solid), names(PadJoin::None));
    if !solid.is_empty() {
        said.push(format!("Areas join {} solid now.", listed(solid.iter(), 3)));
    }
    if !by_via.is_empty() {
        said.push(format!("Only vias join {} now.", listed(by_via.iter(), 3)));
    }
    if !places.is_empty() {
        said.push(no_room);
    }
    let (tracks, vias) = mended.came();
    let (remove, tracks) = (mended.gone(board), tracks.into_iter().map(New::Track));
    let add: Vec<New> = tracks.chain(vias.into_iter().map(New::Via)).collect();
    let command = (!add.is_empty()).then_some(Command::Route {
        what: Laying::Spokes,
        remove,
        add,
    });
    Ok(Done {
        left,
        places,
        ..Done::new(command.into_iter().chain(mended.joins()), said.join(" "))
    })
}

/// The names of pads, each once, as a pad under a chip often has pieces and holes of the same number.
pub(crate) fn pad_names(board: &Board, pads: &[(u32, u32)]) -> Vec<String> {
    let name = |&(part, pad): &(u32, u32)| {
        let part = board.footprints.get(part as usize)?;
        Some(format!("{}.{}", part.reference(), part.pads.get(pad as usize)?.number))
    };
    let mut names: Vec<String> = pads.iter().filter_map(name).collect();
    names.dedup();
    names
}

/// The board after new tracks and vias are laid, with the spokes that these take from pads or leave them without. The
/// new ones themselves may move for that. What the first `old_zones` areas lacked before stays as it is. `None` when it
/// was stopped.
pub(crate) fn after(laid: &Laid, old_zones: usize, run: &Run) -> Option<Mended> {
    let before = run.world;
    let mut board = before.board().clone();
    Arc::make_mut(&mut board.tracks).extend(laid.tracks.iter().cloned());
    Arc::make_mut(&mut board.vias).extend(laid.vias.iter().cloned());
    let world = before.filled(&board, run.watch.stop)?;
    let mut known = starved(before);
    known.retain(|pad| (pad.zone as usize) < old_zones);
    let new: Vec<Starved> = starved(&world).into_iter().filter(|pad| !known.contains(pad)).collect();
    let old = (before.board().tracks.len(), before.board().vias.len());
    let is_new = |item: Item| match item {
        Item::Track(n) => n as usize >= old.0,
        Item::Via(n) => n as usize >= old.1,
        _ => false,
    };
    mend(&world, &new, is_new, run.watch)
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

/// The pads of a board that nothing gave their spokes, by name. Such as "U1.2 on F.Cu", as a pad with a hole can lack
/// them on one layer and have them on another.
pub(crate) fn lacking(mended: &Mended) -> Vec<Place> {
    let board = mended.world.board();
    let place = |starved: &Starved| {
        let part = board.footprints.get(starved.footprint as usize)?;
        let pad = part.pads.get(starved.pad as usize)?;
        let layer = &board.layers.get(usize::from(starved.layer.0))?.name;
        let text = format!("{}.{} on {layer}", part.reference(), pad.number);
        Some(Place::new(
            text,
            shape::pad_centre(pad, &part.place),
            Some(starved.layer),
        ))
    };
    mended.left.iter().filter_map(place).collect()
}

#[cfg(test)]
#[path = "../../../../connect/tests/common/sketch.rs"]
pub(super) mod sketch;
#[cfg(test)]
mod tests;

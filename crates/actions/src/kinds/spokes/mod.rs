//! Adding the thermal spokes that pads in copper areas lack.
//!
//! - `mending`: the pads mended one after the other, with tracks moved out of the way where that is allowed

mod mending;

use std::sync::Arc;

use ecad_check::drc::{self, Kind as Fault, Limit};
use ecad_edit::{Command, Groups, Item, Laying, New};
use ecad_model::{Severity, Zone};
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
    about: "Adds the thermal spokes that pads in copper areas lack, over the whole board, which mends \"Not enough \
            thermal relief spokes\". Do it once areas and tracks are there. Where tracks of other nets leave no room, \
            these are laid again elsewhere, but for locked ones. It names each pad with no room for them.",
    takes: || json!({ "move_tracks": { "type": "boolean", "description": "Move tracks to make room. Usual: true." } }),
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
        return Err("No pads lack thermal spokes.".into());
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
    if mended.mended == 0 {
        return Ok(Done {
            left,
            places,
            ..Done::new([], no_room)
        });
    }
    let mut said = format!("Mended {}.", counted(mended.mended, "pad"));
    if !mended.moved.is_empty() {
        said = format!("{said} Moved tracks{} to make room.", of_nets(board, &mended.moved));
    }
    if !places.is_empty() {
        said = format!("{said} {no_room}");
    }
    let (tracks, vias) = mended.came();
    let command = Command::Route {
        what: Laying::Spokes,
        remove: mended.gone(board),
        add: tracks
            .into_iter()
            .map(New::Track)
            .chain(vias.into_iter().map(New::Via))
            .collect(),
    };
    Ok(Done {
        left,
        places,
        ..Done::new([command], said)
    })
}

/// The board after new tracks and vias are laid, with the spokes that these take from pads or leave them without. The
/// new ones themselves may move for that. `None` when it was stopped.
pub(crate) fn after(laid: &Laid, run: &Run) -> Option<Mended> {
    let before = run.world;
    let mut board = before.board().clone();
    Arc::make_mut(&mut board.tracks).extend(laid.tracks.iter().cloned());
    Arc::make_mut(&mut board.vias).extend(laid.vias.iter().cloned());
    let world = before.filled(&board, run.watch.stop)?;
    let known = starved(before);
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
mod sketch;
#[cfg(test)]
mod tests;

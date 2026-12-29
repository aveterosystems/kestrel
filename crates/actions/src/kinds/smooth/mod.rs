//! Laying tracks that are there already as a designer would.
//!
//! - this file: what is asked for, and what is said of it
//! - `harmless`: smoothing that the design rule check finds nothing worse after

mod harmless;

use std::collections::HashSet;

use ecad_edit::{Groups, Item};
use ecad_model::Nm;
use serde_json::json;

pub(crate) use harmless::{Harmless, smooth};

use crate::{Action, Done, Kind, Run, given::Given, words::counted};

pub(crate) const KIND: Kind = Kind {
    name: "smooth_tracks",
    about: "Lays tracks that are there already as a designer would: needless corners and small jogs go, right angles \
            become 45 degrees, and tracks leave long pads straight, evenly apart where there is room. It keeps every \
            rule and makes no track longer. Locked tracks, arcs, pairs and tuned nets stay. \
            route_nets does it for what it lays, so use it on tracks drawn otherwise.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" }, "description": "Default all." },
        })
    },
    needs: &[],
    verbs: ("Smoothing", "Smoothed", "Couldn't smooth"),
    object: "tracks",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let nets = given.nets("nets")?;
    let tracks = given.board.tracks.iter().zip(0..);
    let tracks = tracks.filter(|(track, _)| nets.is_empty() || nets.contains(&track.net));
    Ok(Action::SmoothTracks {
        tracks: tracks.map(|(_, n)| n).collect(),
    })
}

pub(crate) fn run(tracks: &[u32], run: &Run) -> Result<Done, String> {
    if tracks.is_empty() {
        return Err("No tracks to smooth.".into());
    }
    let groups = Groups::on(run.world.board());
    if tracks.iter().all(|&n| groups.is_locked(Item::Track(n))) {
        return Err("These tracks are locked. Unlock them first.".into());
    }
    let done = smooth(run.world, tracks, &HashSet::new(), run.watch).ok_or("Stopped. Nothing was changed.")?;
    if done.commands.is_empty() {
        return Err("These tracks are smooth already.".into());
    }
    let said = said(&done, run.length);
    Ok(Done::new(done.commands, said))
}

/// Such as "Smoothed 45 tracks. Corners: 49, now 45. Right angles: 8, now 2. 4 mm shorter."
fn said(done: &Harmless, length: &dyn Fn(Nm) -> String) -> String {
    let (before, after) = (done.before, done.after);
    let mut said = format!("Smoothed {}.", counted(done.changed, "track"));
    let counts = [
        ("Corners", before.corners, after.corners),
        ("Right angles", before.sharp, after.sharp),
    ];
    for (name, before, after) in counts.into_iter().filter(|(_, before, after)| before != after) {
        said += &format!(" {name}: {before}, now {after}.");
    }
    // Less than this shows as nothing.
    const LEAST: Nm = 10_000;
    let shorter = (before.length - after.length) as Nm;
    if shorter >= LEAST {
        said += &format!(" {} shorter.", length(shorter));
    }
    said
}

//! How near a net is to its length or its delay with copper that is still on its way to it.

use ecad_connect::copper_depths;
use ecad_model::{NetId, Nm, Track, Via};

use super::aim::{Gauge, Measure, asked_of};
use crate::route::{Laid, ends, length_of};
use crate::world::World;

/// Where the net of `laid` stands with that copper. `measure` tells how long a net is without it. `None` when no rule
/// asks for a length.
// shortcut: a loop that this copper is to replace counts until it is laid; leave it out once a route tells what it is
pub fn gauge_with(world: &World, laid: &[&Laid], measure: &dyn Fn(NetId) -> Measure) -> Option<Gauge> {
    let tracks: Vec<&Track> = laid.iter().flat_map(|laid| &laid.tracks).collect();
    let last = *tracks.last()?;
    let (target, in_time) = asked_of(world, last);
    let target = target?;
    let rules = world.rules();
    let before = measure(last.net);
    let along = tracks.iter().map(|track| match in_time {
        true => length_of(track) * rules.track_delay(track.net, track.layer, track.width),
        false => length_of(track),
    });
    let depths = copper_depths(world.board());
    let down = laid.iter().flat_map(|laid| &laid.vias).map(|via| {
        let height = height(via, &tracks, &depths) as f64;
        height * if in_time { rules.via_delay(via.net) } else { 1.0 }
    });
    let start = if in_time { before.delay } else { before.length as f64 };
    Some(Gauge {
        now: start + along.sum::<f64>() + down.sum::<f64>(),
        target: Some(target),
        in_time,
    })
}

/// Between the layers of the tracks that meet at it, not the whole hole.
fn height(via: &Via, tracks: &[&Track], depths: &[Nm]) -> Nm {
    let meets = |track: &&&Track| {
        let (start, end) = ends(track);
        start == via.at || end == via.at
    };
    let used = tracks.iter().filter(meets);
    let used: Vec<Nm> = used.filter_map(|t| depths.get(t.layer.0 as usize).copied()).collect();
    used.iter()
        .max()
        .zip(used.iter().min())
        .map_or(0, |(low, high)| low - high)
}

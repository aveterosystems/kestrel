//! Halves that went narrow to fit between the pads they start and end on, made as wide as they should be from where
//! there is room. They were laid as far from each other as wide ones are, so the gap is right as well.

use std::sync::Arc;

use ecad_model::{NetId, Nm, Point, Track, TrackShape};

use crate::many::world_with;
use crate::room::Room;
use crate::route::Laid;
use crate::shape::Corners;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// How finely the places are looked for between which there is room.
const STEP: f64 = 100_000.0;
/// A wider part has to be so many widths long, as each change of width is one the signal meets.
const LONG_ENOUGH: f64 = 2.0;

/// The tracks of each net in turn at `width`, wherever that has room beside all else. `world` is without them.
pub(super) fn widened(world: &World, laid: Laid, nets: [NetId; 2], width: Nm) -> Laid {
    nets.into_iter().fold(laid, |laid, net| {
        let with = world_with(world, &laid);
        let tracks = laid
            .tracks
            .iter()
            .flat_map(|track| match track.net == net && track.width < width {
                true => wider(&with, track, width),
                false => vec![*track],
            });
        Laid {
            tracks: tracks.collect(),
            vias: laid.vias.clone(),
        }
    })
}

/// A straight track in up to three parts, of which the longest that has room is wide.
fn wider(world: &Arc<World>, track: &Track, width: Nm) -> Vec<Track> {
    let TrackShape::Line { start, end } = track.shape else {
        return vec![*track];
    };
    let pen = Pen {
        net: track.net,
        width,
        layer: track.layer,
    };
    let mut room = Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive);
    let long = start.distance(end);
    let count = (long / STEP).ceil().max(1.0) as usize;
    let at = |n: usize| match n {
        _ if n == count => end,
        _ => {
            let part = n as f64 / count as f64;
            start
                + Point::new(
                    ((end.x - start.x) as f64 * part) as Nm,
                    ((end.y - start.y) as f64 * part) as Nm,
                )
        }
    };
    let (mut best, mut from) = ((0, 0), 0);
    for n in 0..count {
        match room.is_clear(at(n), at(n + 1)) {
            true if n + 1 - from > best.1 - best.0 => best = (from, n + 1),
            true => {}
            false => from = n + 1,
        }
    }
    let (from, to) = best;
    let is_worth_it = (from, to) == (0, count) || at(from).distance(at(to)) >= LONG_ENOUGH * width as f64;
    if from == to || !is_worth_it {
        return vec![*track];
    }
    let part = |a: usize, b: usize, width: Nm| {
        (a < b).then(|| Track {
            shape: TrackShape::Line {
                start: at(a),
                end: at(b),
            },
            width,
            ..*track
        })
    };
    let parts = [
        part(0, from, track.width),
        part(from, to, width),
        part(to, count, track.width),
    ];
    parts.into_iter().flatten().collect()
}

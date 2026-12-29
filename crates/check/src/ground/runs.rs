//! Tracks of other nets on a ground layer, joined end to end.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, NetId, Nm, Point, Track, TrackShape};

use super::Run;
use super::copper::is_ground_net;
use super::cuts::farthest;
use super::regions::{join, root};

/// Every run on a layer, the longest first. Tracks belong together where their ends meet.
pub(super) fn runs(board: &Board, layer: LayerId) -> Vec<Run> {
    let is_other = |track: &&Track| track.layer == layer && !is_ground_net(board, track.net);
    let tracks: Vec<&Track> = board.tracks.iter().filter(is_other).collect();
    let mut leader: Vec<u32> = (0..tracks.len() as u32).collect();
    let mut met: HashMap<(NetId, Point), u32> = HashMap::new();
    for (n, track) in (0..).zip(&tracks) {
        for end in ends_of(track) {
            let first = *met.entry((track.net, end)).or_insert(n);
            join(&mut leader, first, n);
        }
    }
    let mut together: HashMap<u32, Vec<&Track>> = HashMap::new();
    for (n, track) in (0..).zip(&tracks) {
        together.entry(root(&mut leader, n)).or_default().push(track);
    }
    let run = |tracks: Vec<&Track>| Run {
        net: tracks[0].net,
        layer,
        length: tracks.iter().map(|track| length_of(track)).sum::<f64>() as Nm,
        ends: farthest(tracks.iter().flat_map(|track| ends_of(track)).collect()),
    };
    let mut runs: Vec<Run> = together.into_values().map(run).collect();
    runs.sort_by_key(|run| (-run.length, run.net, run.ends[0].x, run.ends[0].y));
    runs
}

pub(super) fn ends_of(track: &Track) -> [Point; 2] {
    match track.shape {
        TrackShape::Line { start, end } => [start, end],
        TrackShape::Arc(arc) => [arc.start, arc.end],
    }
}

pub(super) fn middle_of(track: &Track) -> Point {
    match track.shape {
        TrackShape::Line { start, end } => Point::new((start.x + end.x) / 2, (start.y + end.y) / 2),
        TrackShape::Arc(arc) => arc.mid,
    }
}

pub(super) fn length_of(track: &Track) -> f64 {
    match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(arc) => arc.length(),
    }
}

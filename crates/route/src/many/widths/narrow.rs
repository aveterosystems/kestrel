//! What is narrower than its net asks for once all is laid is made as wide as there is room for.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::{Nm, Point, Track, TrackShape};

use crate::many::lay::exact::{first_clashes, world_with};
use crate::room::{NOWHERE, Room};
use crate::route::{Laid, widths};
use crate::shape::Corners;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// Widths are tried in steps of this.
const STEP: Nm = 50_000;

/// Gives each narrow part the greatest width that has room along all of it.
pub(in crate::many) fn widen(world: &World, laid: &mut Laid) {
    let is_narrow = |track: &Track| track.width < usual(world, track);
    let runs = runs(&laid.tracks, is_narrow);
    if runs.is_empty() {
        return;
    }
    let with = world_with(world, laid);
    let before = laid.tracks.clone();
    let mut wider: Vec<Vec<usize>> = Vec::new();
    for run in runs {
        let usual = usual(world, &before[run[0]]);
        let least = before[run[0]].width;
        let width = |steps: Nm| (least + steps * STEP).min(usual);
        // What has no room at some width has none at a greater one.
        let (mut fits, mut most) = (0, (usual - least + STEP - 1) / STEP);
        while fits < most {
            let middle = (fits + most + 1) / 2;
            if has_room(&with, &before, &run, width(middle)) {
                fits = middle;
            } else {
                most = middle - 1;
            }
        }
        if fits > 0 {
            run.iter().for_each(|&n| laid.tracks[n].width = width(fits));
            wider.push(run);
        }
    }
    // Each has room beside the others as they were. Two that both got wider may not.
    while !wider.is_empty() {
        let clash = first_clashes(&world_with(world, laid), laid);
        if clash.is_empty() {
            return;
        }
        let is_wrong = |run: &Vec<usize>| clash.contains(&before[run[0]].net);
        let all = !wider.iter().any(is_wrong);
        wider.retain(|run| {
            let goes = all || is_wrong(run);
            if goes {
                run.iter().for_each(|&n| laid.tracks[n].width = before[n].width);
            }
            !goes
        });
    }
}

pub(in crate::many) fn usual(world: &World, track: &Track) -> Nm {
    widths(world, track.net, track.layer, NOWHERE).usual
}

fn has_room(with: &Arc<World>, tracks: &[Track], run: &[usize], width: Nm) -> bool {
    let (net, layer) = (tracks[run[0]].net, tracks[run[0]].layer);
    let pen = Pen { net, width, layer };
    let mut room = Room::new(with.clone(), Tool::Track(pen), Corners::FortyFive);
    let mut legs = run.iter().filter_map(|&n| ends(&tracks[n]));
    legs.all(|(a, b)| room.is_clear(a, b))
}

/// Those of the tracks that are wanted, with those that hang together on a layer as one.
pub(in crate::many) fn runs(tracks: &[Track], is_wanted: impl Fn(&Track) -> bool) -> Vec<Vec<usize>> {
    let is_one = |n: &usize| ends(&tracks[*n]).is_some() && is_wanted(&tracks[*n]);
    let mut left: BTreeSet<usize> = (0..tracks.len()).filter(is_one).collect();
    let mut runs = Vec::new();
    while let Some(first) = left.pop_first() {
        let mut run = vec![first];
        let mut at = 0;
        while at < run.len() {
            let touches = |&other: &usize| {
                let (one, other) = (&tracks[run[at]], &tracks[other]);
                let share =
                    |((a, b), (c, d)): ((Point, Point), (Point, Point))| [c, d].contains(&a) || [c, d].contains(&b);
                one.net == other.net && one.layer == other.layer && ends(one).zip(ends(other)).is_some_and(share)
            };
            let next: Vec<usize> = left.iter().copied().filter(touches).collect();
            next.iter().for_each(|n| {
                left.remove(n);
            });
            run.extend(next);
            at += 1;
        }
        runs.push(run);
    }
    runs
}

/// Everything laid here is straight.
pub(in crate::many) fn ends(track: &Track) -> Option<(Point, Point)> {
    match track.shape {
        TrackShape::Line { start, end } => Some((start, end)),
        TrackShape::Arc(_) => None,
    }
}

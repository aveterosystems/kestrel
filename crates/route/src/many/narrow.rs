//! What is narrower than its net asks for once all is laid: made as wide as there is room for, and told, so that the
//! designer can judge the current.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::{NetId, Nm, Point, Track, TrackShape};
use ecad_rules::shape::pad_centre;
use ecad_rules::{Item, ItemId};

use super::lay::{first_clashes, world_with};
use crate::room::{NOWHERE, Room};
use crate::route::{Laid, drill, widths};
use crate::shape::Corners;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// A narrower track between a pad and the full width, or a smaller via.
#[derive(Clone, Debug, PartialEq)]
pub struct Neck {
    pub net: NetId,
    /// The nearest pad of the net.
    pub pad: ItemId,
    pub width: Nm,
    /// What the net asks for.
    pub usual: Nm,
    /// `None` for a via.
    pub length: Option<Nm>,
}

/// Widths are tried in steps of this.
const STEP: Nm = 50_000;

/// Tracks are measured in pieces of this at most.
const PIECE: f64 = 10_000.0;

/// Gives each narrow part the greatest width that has room along all of it.
pub(super) fn widen(world: &World, laid: &mut Laid) {
    let runs = runs(world, laid);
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

/// The longest of the narrowest parts of each net, and its smaller vias.
pub(super) fn necks(world: &World, laid: &Laid) -> Vec<Neck> {
    let mut necks: Vec<Neck> = Vec::new();
    for run in runs(world, laid) {
        let tracks = || run.iter().map(|&n| &laid.tracks[n]);
        let places = tracks().filter_map(ends).flat_map(|(a, b)| [a, b]);
        let first = &laid.tracks[run[0]];
        if tracks().all(|track| outside_pads(world, track) == 0) {
            continue;
        }
        necks.extend(nearest_pad(world, first.net, places).map(|pad| Neck {
            net: first.net,
            pad,
            width: tracks().map(|track| track.width).min().unwrap_or(first.width),
            usual: usual(world, first),
            length: Some(tracks().map(|track| outside_pads(world, track)).sum()),
        }));
    }
    for via in &laid.vias {
        let usual = drill(world, via.net, NOWHERE, via.kind, via.span, None).size;
        let pad = nearest_pad(world, via.net, std::iter::once(via.at)).filter(|_| via.size < usual);
        necks.extend(pad.map(|pad| Neck {
            net: via.net,
            pad,
            width: via.size,
            usual,
            length: None,
        }));
    }
    necks.sort_by_key(|neck| {
        (
            neck.net,
            neck.length.is_none(),
            neck.width,
            std::cmp::Reverse(neck.length),
        )
    });
    necks.dedup_by_key(|neck| (neck.net, neck.length.is_none()));
    necks
}

fn usual(world: &World, track: &Track) -> Nm {
    widths(world, track.net, track.layer, NOWHERE).usual
}

fn has_room(with: &Arc<World>, tracks: &[Track], run: &[usize], width: Nm) -> bool {
    let (net, layer) = (tracks[run[0]].net, tracks[run[0]].layer);
    let pen = Pen { net, width, layer };
    let mut room = Room::new(with.clone(), Tool::Track(pen), Corners::FortyFive);
    let mut legs = run.iter().filter_map(|&n| ends(&tracks[n]));
    legs.all(|(a, b)| room.is_clear(a, b))
}

/// The narrower tracks, those that hang together on a layer as one.
fn runs(world: &World, laid: &Laid) -> Vec<Vec<usize>> {
    let is_narrow = |track: &Track| ends(track).is_some() && track.width < usual(world, track);
    let mut left: BTreeSet<usize> = (0..laid.tracks.len()).filter(|&n| is_narrow(&laid.tracks[n])).collect();
    let mut runs = Vec::new();
    while let Some(first) = left.pop_first() {
        let mut run = vec![first];
        let mut at = 0;
        while at < run.len() {
            let touches = |&other: &usize| {
                let (one, other) = (&laid.tracks[run[at]], &laid.tracks[other]);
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
fn ends(track: &Track) -> Option<(Point, Point)> {
    match track.shape {
        TrackShape::Line { start, end } => Some((start, end)),
        TrackShape::Arc(_) => None,
    }
}

/// How long a track is without what lies in pads of its net, which carry the current there.
fn outside_pads(world: &World, track: &Track) -> Nm {
    let Some((a, b)) = ends(track) else { return 0 };
    let layers = std::iter::once(track.layer).collect();
    let near = world.near(a, b, 0, layers).filter(|&n| world.thing(n).net == track.net);
    let pads: Vec<_> = near.filter(|&n| matches!(world.item(n), Some(Item::Pad(..)))).collect();
    let length = a.distance(b);
    let count = (length / PIECE).ceil().max(1.0) as Nm;
    let middle = |n: Nm| {
        a + Point::new(
            (b - a).x * (2 * n + 1) / (2 * count),
            (b - a).y * (2 * n + 1) / (2 * count),
        )
    };
    let is_outside = |at: Point| {
        let mut bodies = pads.iter().map(|&n| &world.thing(n).body(world.board()).copper);
        !bodies.any(|copper| copper.contains(at))
    };
    (0..count).filter(|&n| is_outside(middle(n))).count() as Nm * length as Nm / count
}

fn nearest_pad(world: &World, net: NetId, places: impl Iterator<Item = Point> + Clone) -> Option<ItemId> {
    let pads = (0..world.len() as u32).filter(|&n| world.thing(n).net == net);
    let pads = pads.filter_map(|n| match world.item(n)? {
        Item::Pad(part, pad) => Some((world.thing(n).id, pad_centre(pad, &part.place))),
        _ => None,
    });
    let far = |middle: Point| places.clone().map(|at| at.distance(middle)).fold(f64::MAX, f64::min);
    pads.map(|(id, middle)| (far(middle), id))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

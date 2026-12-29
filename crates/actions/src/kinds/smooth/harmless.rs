//! Smoothing that leaves nothing worse, by the design rule check. A stretch that is better by itself can still take a
//! spoke from a pad once the areas are filled round it, or cut an area in two. What changed there is left as it was then.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind as Fault, Limit, Progress};
use ecad_edit::{Command, Outcome};
use ecad_model::{Board, LayerId, NetId, Nm, Point, Severity};
use ecad_route::{Smoothed, World, renew_teardrops, smooth_tracks};
use ecad_rules::ItemId;
use ecad_rules::shape::{self, Core, Outline, Part};

use crate::Watch;

/// What came of it, and its steps on the board, with the teardrops that go with the tracks.
pub(crate) struct Harmless {
    pub smoothed: Smoothed,
    pub commands: Vec<Command>,
}

/// So far from what got worse tracks stay as they were at first. It doubles every time.
const FIRST_REACH: Nm = 500_000;
/// After so many times it's farther than any board.
const TIMES: u32 = 12;
/// A figure may be worse by this share of its limit, as crosstalk is no exact figure.
const TOLERANCE: f64 = 0.02;

/// Smooths tracks of a board. `None` when it was stopped, and no commands when nothing gets better.
pub(crate) fn smooth(world: &Arc<World>, tracks: &[u32], watch: Watch) -> Option<Harmless> {
    let world = world.filled(world.board(), watch.stop)?;
    let mut keep = HashSet::new();
    let mut first: Option<(Checked, Vec<Finding>)> = None;
    for time in 0..TIMES {
        let mut smoothed = smooth_tracks(&world, tracks, &keep, watch.stop)?;
        let Some((commands, after)) = steps(&world, &smoothed) else {
            break;
        };
        if watch.is_stopped() {
            return None;
        }
        let (checked, before) = match &mut first {
            Some(first) => first,
            None => {
                let checked = Checked::new(world.rules().after(world.board()), &Progress::default())?;
                let before = checked.findings();
                first.insert((checked, before))
            }
        };
        let after = world.filled(&after, watch.stop)?;
        checked.update(after.board(), &Progress::default());
        let worse = worse(world.board(), before, after.board(), &checked.findings());
        if worse.is_empty() {
            smoothed.world = after;
            return Some(Harmless { smoothed, commands });
        }
        keep.extend(near(world.board(), &smoothed.changed, &worse, FIRST_REACH << time));
    }
    let all = (0..world.board().tracks.len() as u32).collect();
    Some(Harmless {
        smoothed: smooth_tracks(&world, tracks, &all, watch.stop)?,
        commands: Vec::new(),
    })
}

/// The steps that lay smooth tracks, and the board after them. `None` when there are none.
fn steps(world: &World, smoothed: &Smoothed) -> Option<(Vec<Command>, Board)> {
    let before = world.board();
    let lay = smoothed.command.clone()?;
    let laid = lay.on(before).ok()?;
    let step = Outcome::joined(before, std::slice::from_ref(&laid));
    let renew = step.and_then(|step| renew_teardrops(before, &step));
    let after = match &renew {
        Some(renew) => renew.on(&laid.board).ok()?.board,
        None => laid.board,
    };
    Some((std::iter::once(lay).chain(renew).collect(), after))
}

/// What a finding is about, whichever number its tracks have.
#[derive(PartialEq, Eq, Hash)]
enum About {
    Track(NetId, LayerId),
    Item(ItemId),
}

/// The places of findings that weren't there before, or not as bad.
fn worse(old_board: &Board, before: &[Finding], new_board: &Board, after: &[Finding]) -> Vec<Point> {
    let mut known: HashMap<(Fault, Vec<About>), Vec<&Finding>> = HashMap::new();
    for finding in before {
        known.entry(key(old_board, finding)).or_default().push(finding);
    }
    let mut worse = Vec::new();
    for finding in after.iter().filter(|finding| finding.severity > Severity::Excluded) {
        let mut like = known.get_mut(&key(new_board, finding));
        let same = like.iter().flat_map(|all| all.iter().enumerate());
        let same = same.filter(|(_, old)| excess(finding) <= excess(old) + TOLERANCE);
        let nearest = same.min_by(|(_, a), (_, b)| {
            let far = |old: &Finding| old.at.distance(finding.at);
            far(a).total_cmp(&far(b))
        });
        match (nearest.map(|(n, _)| n), &mut like) {
            (Some(n), Some(like)) => {
                like.swap_remove(n);
            }
            _ => worse.push(finding.at),
        }
    }
    worse
}

fn key(board: &Board, finding: &Finding) -> (Fault, Vec<About>) {
    let about = |item: &ItemId| match item {
        ItemId::Track(n) => match board.tracks.get(*n as usize) {
            Some(track) => About::Track(track.net, track.layer),
            None => About::Item(*item),
        },
        _ => About::Item(*item),
    };
    (finding.kind, finding.items.iter().map(about).collect())
}

/// How far a finding is over its limit, as a share of that.
fn excess(finding: &Finding) -> f64 {
    match (finding.wanted, finding.found) {
        (Some(Limit::AtLeast(least)), Some(found)) => (least - found) as f64 / least.max(1) as f64,
        (Some(Limit::AtMost(most)), Some(found)) => (found - most) as f64 / most.max(1) as f64,
        _ => 0.0,
    }
}

/// The changed tracks that are near one of these places, and the nearest to each.
fn near(board: &Board, changed: &[u32], places: &[Point], reach: Nm) -> Vec<u32> {
    let far = |n: u32, at: Point| {
        let place = Outline::new(vec![Part::new(Core::Point(at), 0.0)]);
        let near = shape::track(&board.tracks[n as usize]).nearest(&place, f64::MAX);
        near.map_or(f64::MAX, |near| near.distance)
    };
    let mut near = Vec::new();
    for &at in places {
        let mut all: Vec<(f64, u32)> = changed.iter().map(|&n| (far(n, at), n)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let within = all.iter().enumerate();
        let within = within.take_while(|(place, (far, _))| *place == 0 || *far <= reach as f64);
        near.extend(within.map(|(_, (_, n))| *n));
    }
    near
}

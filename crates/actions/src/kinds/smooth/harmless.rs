//! Smoothing that leaves nothing worse, by the design rule check. A stretch that is better by itself can still take a
//! spoke from a pad once the areas are filled round it, or cut an area in two. What changed there is left as it was then.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind as Fault, Limit, Progress};
use ecad_edit::{Command, Item, Outcome};
use ecad_model::{Board, LayerId, NetId, Nm, Point, Severity, Track, TrackShape};
use ecad_route::{Size, Smoothed, World, renew_teardrops, smooth_tracks};
use ecad_rules::ItemId;
use ecad_rules::shape::{self, Core, Outline, Part};

use crate::Watch;

/// What came of it. The commands are one step on the board, and none when nothing gets better.
pub(crate) struct Harmless {
    pub commands: Vec<Command>,
    /// How many tracks are not as they were.
    pub changed: usize,
    pub before: Size,
    pub after: Size,
    /// The board after it, with its areas filled.
    pub world: Arc<World>,
}

/// So far from what got worse tracks stay as they were at first. It doubles every time.
const FIRST_REACH: Nm = 500_000;
/// After so many times it's farther than any board.
const TIMES: u32 = 12;
/// What stayed near something may get better once the rest is laid, but hardly more often than this.
const PASSES: usize = 5;
/// A figure may be worse by this share of its limit, as crosstalk is no exact figure.
const TOLERANCE: f64 = 0.02;

/// Smooths tracks of a board, whose first tracks can be kept as they are. `None` when it was stopped.
pub(crate) fn smooth(world: &Arc<World>, tracks: &[u32], keep: &HashSet<u32>, watch: Watch) -> Option<Harmless> {
    let world = world.filled(world.board(), watch.stop)?;
    let mut checks = Checks::default();
    let mut done = Harmless {
        commands: Vec::new(),
        changed: 0,
        before: Size::default(),
        after: Size::default(),
        world: world.clone(),
    };
    let mut tracks = tracks.to_vec();
    for pass in 0..PASSES {
        let Some(step) = once(&done.world, &tracks, keep, &mut checks, watch)? else {
            break;
        };
        if pass == 0 {
            done.before = step.smoothed.before;
        }
        done.after = step.smoothed.after;
        done.world = step.world;
        done.commands.extend(step.commands);
        let added = step.outcome.change.added.iter().copied();
        let still = tracks
            .iter()
            .filter_map(|&n| step.outcome.change.follow(Item::Track(n)));
        tracks = still.chain(added).filter_map(track_number).collect();
        if step.is_last {
            break;
        }
    }
    let now: HashSet<TrackPlace> = done.world.board().tracks.iter().map(place).collect();
    let old = world.board().tracks.iter();
    done.changed = old.filter(|track| !now.contains(&place(track))).count();
    Some(done)
}

fn track_number(item: Item) -> Option<u32> {
    match item {
        Item::Track(n) => Some(n),
        _ => None,
    }
}

type TrackPlace = (NetId, LayerId, Nm, Point, Point);

fn place(track: &Track) -> TrackPlace {
    let (a, b) = match track.shape {
        TrackShape::Line { start, end } => (start, end),
        TrackShape::Arc(arc) => (arc.start, arc.end),
    };
    (track.net, track.layer, track.width, a.min(b), a.max(b))
}

/// The findings before anything was smoothed, and those of the board that was checked last.
#[derive(Default)]
struct Checks(Option<(Checked, Before)>);

/// Findings with the board that they are of.
type Before = (Arc<World>, Vec<Finding>);

impl Checks {
    /// The places where a board is worse than the first one. `before` is that one, if there was none yet.
    fn worse(&mut self, before: &Arc<World>, after: &World) -> Option<Vec<Point>> {
        let (checked, (first, findings)) = match &mut self.0 {
            Some(known) => known,
            None => {
                let checked = Checked::new(before.rules().after(before.board()), &Progress::default())?;
                let findings = checked.findings();
                self.0.insert((checked, (before.clone(), findings)))
            }
        };
        checked.update(after.board(), &Progress::default());
        Some(worse(first.board(), findings, after.board(), &checked.findings()))
    }
}

/// One smoothing that makes nothing worse.
struct Step {
    smoothed: Smoothed,
    commands: Vec<Command>,
    outcome: Outcome,
    world: Arc<World>,
    /// Whether another pass can find nothing: nothing had to stay for the sake of something else, and no teardrop is new.
    is_last: bool,
}

/// Smooths, and does it again with more left as it was until nothing is worse. `None` in it when nothing gets better.
fn once(
    world: &Arc<World>,
    tracks: &[u32],
    kept: &HashSet<u32>,
    checks: &mut Checks,
    watch: Watch,
) -> Option<Option<Step>> {
    let mut keep = kept.clone();
    for time in 0..TIMES {
        let smoothed = smooth_tracks(world, tracks, &keep, watch.stop)?;
        let Some((commands, outcome)) = steps(world, &smoothed) else {
            break;
        };
        let after = world.filled(&outcome.board, watch.stop)?;
        let worse = checks.worse(world, &after)?;
        if watch.is_stopped() {
            return None;
        }
        if worse.is_empty() {
            let has_teardrops = commands.len() > 1;
            return Some(Some(Step {
                smoothed,
                commands,
                outcome,
                world: after,
                is_last: keep.len() == kept.len() && !has_teardrops,
            }));
        }
        keep.extend(near(world.board(), &smoothed.changed, &worse, FIRST_REACH << time));
    }
    Some(None)
}

/// The commands that lay smooth tracks with their teardrops, and what comes of them. `None` when there are none.
fn steps(world: &World, smoothed: &Smoothed) -> Option<(Vec<Command>, Outcome)> {
    let before = world.board();
    let lay = smoothed.command.clone()?;
    let laid = lay.on(before).ok()?;
    let Some(renew) = renew_teardrops(before, &laid) else {
        return Some((vec![lay], laid));
    };
    let renewed = renew.on(&laid.board).ok()?;
    let both = Outcome::joined(before, &[laid, renewed])?;
    Some((vec![lay, renew], both))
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

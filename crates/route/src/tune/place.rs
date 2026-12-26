//! The bends on the board: for each tuned track, its own start, the bends moved to its side of the middle line,
//! and its own end. The two tracks of a pair turn the same way at every corner and back again, so that both gain
//! the same length.

use ecad_edit::Item;
use ecad_model::{Point, Track, TrackShape};

use super::Tuning;
use super::aim::{Gauge, Goal};
use super::base::{Base, Line, ends};
use super::pattern::Bends;
use crate::clash::{self, Clash};
use crate::room::Room;
use crate::route::Laid;
use crate::shape::offset;

/// The tracks as they are, before any bends.
pub(super) fn unbent(base: &Base, gauge: Gauge) -> Tuning {
    Tuning {
        laid: Laid::default(),
        replaced: Vec::new(),
        gauge,
        clashes: Vec::new(),
        count: 0,
        amplitude: 0,
        spacing: 0,
        end: base.origin,
    }
}

/// Whether the bends of every track keep clear of everything.
pub(super) fn is_clear(base: &Base, rooms: &mut [Room], bends: &Bends, way: (f64, f64), side: f64) -> bool {
    let middle = middle_line(base, bends, way, side);
    base.lines.iter().zip(rooms).all(|(line, room)| {
        let bent = offset(&middle, by(base, line, way));
        bent.windows(2).all(|leg| room.is_clear(leg[0], leg[1]))
    })
}

/// The bends as tracks in place of those that are tuned, with the gauge and what they are too close to.
pub(super) fn tuning(
    base: &Base,
    rooms: &mut [Room],
    goal: &Goal,
    bends: Bends,
    way: (f64, f64),
    side: f64,
    is_marked: bool,
) -> Tuning {
    if bends.count == 0 {
        return unbent(base, goal.gauge(0.0));
    }
    let middle = middle_line(base, &bends, way, side);
    let mut tuning = unbent(base, goal.gauge(0.0));
    let mut added = 0.0;
    let mut clashes: Vec<Clash> = Vec::new();
    for (line, room) in base.lines.iter().zip(rooms) {
        let bent = offset(&middle, by(base, line, way));
        if is_marked {
            clashes.extend(bent.windows(2).flat_map(|leg| room.clashes(leg[0], leg[1])));
        }
        let points = whole(base, line, &bent, way);
        added += length(&points) - length(&[ends(&line.track).0, ends(&line.track).1]);
        tuning
            .laid
            .tracks
            .extend(points.windows(2).map(|leg| track(&line.track, leg[0], leg[1])));
        tuning.replaced.push(Item::Track(line.n));
    }
    tuning.gauge = goal.gauge(added / base.lines.len() as f64);
    tuning.clashes = clash::worst_of_each(clashes);
    tuning.count = bends.count;
    tuning.amplitude = bends.amplitude.round() as i64;
    tuning.spacing = bends.spacing.round() as i64;
    tuning.end = middle.last().copied().unwrap_or(base.origin);
    tuning
}

/// The bends along the middle line, from the origin.
fn middle_line(base: &Base, bends: &Bends, way: (f64, f64), side: f64) -> Vec<Point> {
    bends.placed(base.origin, way, (-way.1 * side, way.0 * side))
}

/// How far a track is to the left of the middle line, going `way`.
fn by(base: &Base, line: &Line, way: (f64, f64)) -> f64 {
    let is_forward = way.0 * base.way.0 + way.1 * base.way.1 >= 0.0;
    if is_forward { line.offset } else { -line.offset }
}

/// The track from its end behind the bends, through them, to its end ahead of them.
fn whole(base: &Base, line: &Line, bent: &[Point], way: (f64, f64)) -> Vec<Point> {
    let (a, b) = ends(&line.track);
    let along = |p: Point| (p.x - base.origin.x) as f64 * way.0 + (p.y - base.origin.y) as f64 * way.1;
    let (behind, ahead) = if along(a) <= along(b) { (a, b) } else { (b, a) };
    let mut points = vec![behind];
    points.extend_from_slice(bent);
    points.push(ahead);
    points.dedup();
    points
}

fn track(like: &Track, start: Point, end: Point) -> Track {
    Track {
        shape: TrackShape::Line { start, end },
        src: None,
        locked: false,
        ..*like
    }
}

fn length(points: &[Point]) -> f64 {
    points.windows(2).map(|leg| leg[0].distance(leg[1])).sum()
}

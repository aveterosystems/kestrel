//! What is tuned: the straight track under the pointer, or it and the track of the other half of its pair that runs
//! beside it, about the line between them.

use std::fmt;

use ecad_model::{NetId, Point, Track, TrackShape};
use ecad_rules::ItemId;

use super::Tuned;
use crate::route::{Look, find};
use crate::world::World;

/// Why there is nothing to tune somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTune {
    NotATrack,
    /// Arcs are not tuned.
    NotStraight,
    /// The net is not one half of a pair.
    NoPair,
    /// Nothing of the other half runs beside the track.
    NoMate,
}

impl fmt::Display for NoTune {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotATrack => "Click a track to tune its length.",
            Self::NotStraight => "Click a straight part of the track.",
            Self::NoPair => "This net is not one half of a differential pair.",
            Self::NoMate => "The other half of the pair does not run beside this track here.",
        })
    }
}

impl std::error::Error for NoTune {}

/// A straight track that is tuned, as it is on the board.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    pub n: u32,
    pub track: Track,
    /// Its distance from the middle line, to the left of the way that the line goes.
    pub offset: f64,
}

/// One track, or the two of a pair, about a middle line.
#[derive(Clone, Debug)]
pub(crate) struct Base {
    /// The one that was clicked first.
    pub lines: Vec<Line>,
    /// Where the click is, on the middle line.
    pub origin: Point,
    /// The way that the line goes, as a unit step.
    pub way: (f64, f64),
    /// How far the line goes behind the origin, and ahead of it.
    pub behind: f64,
    pub ahead: f64,
    /// The side that bends of one half go to, away from the other half.
    pub away: Option<f64>,
    pub mate: Option<NetId>,
}

/// Mates further apart than this are taken not to run beside each other.
const FARTHEST_MATE: f64 = 5_000_000.0;

pub(crate) fn find_base(world: &World, at: Point, reach: ecad_model::Nm, what: Tuned) -> Result<Base, NoTune> {
    let look = Look {
        at,
        reach,
        layers: world.copper(),
        net: None,
    };
    let spot = find(world, look).ok_or(NoTune::NotATrack)?;
    let ItemId::Track(n) = spot.item else {
        return Err(NoTune::NotATrack);
    };
    let track = *world.board().tracks.get(n as usize).ok_or(NoTune::NotATrack)?;
    let TrackShape::Line { start, end } = track.shape else {
        return Err(NoTune::NotStraight);
    };
    let mate = world.rules().pair(track.net).map(|pair| pair.other);
    if what != Tuned::Length && mate.is_none() {
        return Err(NoTune::NoPair);
    }
    let way = unit(start, end);
    let clicked = Line { n, track, offset: 0.0 };
    let beside = mate.and_then(|mate| beside(world, &track, mate, FARTHEST_MATE));
    let mut base = Base {
        lines: vec![clicked],
        origin: along_line(at, start, way),
        way,
        behind: 0.0,
        ahead: 0.0,
        away: None,
        mate,
    };
    match (what, beside) {
        (Tuned::Pair, None) => return Err(NoTune::NoMate),
        (Tuned::Pair, Some(mate)) => base.add_mate(mate),
        (Tuned::Skew, Some(mate)) => base.away = Some(-distance(&base, &mate.track).signum()),
        _ => {}
    }
    base.find_extent();
    Ok(base)
}

impl Base {
    /// The middle line goes half way to the mate.
    fn add_mate(&mut self, mut mate: Line) {
        let apart = distance(self, &mate.track);
        let left = (-self.way.1, self.way.0);
        self.origin = Point::new(
            self.origin.x + (left.0 * apart / 2.0).round() as i64,
            self.origin.y + (left.1 * apart / 2.0).round() as i64,
        );
        self.lines[0].offset = -apart / 2.0;
        mate.offset = apart / 2.0;
        self.lines.push(mate);
    }

    /// As far as all lines go together.
    fn find_extent(&mut self) {
        let (mut behind, mut ahead) = (f64::NEG_INFINITY, f64::INFINITY);
        for line in &self.lines {
            let (a, b) = ends(&line.track);
            let (a, b) = (self.along(a), self.along(b));
            behind = behind.max(a.min(b));
            ahead = ahead.min(a.max(b));
        }
        (self.behind, self.ahead) = (behind.min(0.0), ahead.max(0.0));
    }

    /// How far a place is along the line from the origin.
    pub fn along(&self, at: Point) -> f64 {
        (at.x - self.origin.x) as f64 * self.way.0 + (at.y - self.origin.y) as f64 * self.way.1
    }

    /// How far a place is to the left of the line.
    pub fn across(&self, at: Point) -> f64 {
        (at.x - self.origin.x) as f64 * -self.way.1 + (at.y - self.origin.y) as f64 * self.way.0
    }
}

/// The track of `mate` that runs beside this one on its layer, the nearest within `farthest` between middles.
pub(crate) fn beside(world: &World, track: &Track, mate: NetId, farthest: f64) -> Option<Line> {
    let (start, end) = ends(track);
    let way = unit(start, end);
    let is_parallel = |other: &Track| {
        let (a, b) = ends(other);
        let other = unit(a, b);
        (way.0 * other.1 - way.1 * other.0).abs() < 1e-3
    };
    let tracks = world.board().tracks.iter().enumerate();
    let near = tracks.filter(|(_, other)| {
        other.net == mate && other.layer == track.layer && matches!(other.shape, TrackShape::Line { .. })
    });
    let overlapping = near.filter(|(_, other)| is_parallel(other) && overlaps(track, other));
    let apart = |other: &Track| across(start, way, ends(other).0).abs();
    let nearest = overlapping
        .filter(|(_, other)| apart(other) < farthest)
        .min_by(|a, b| apart(a.1).total_cmp(&apart(b.1)))?;
    Some(Line {
        n: nearest.0 as u32,
        track: *nearest.1,
        offset: 0.0,
    })
}

/// Whether two parallel tracks share some of their length.
fn overlaps(track: &Track, other: &Track) -> bool {
    let (start, end) = ends(track);
    let way = unit(start, end);
    let along = |p: Point| (p.x - start.x) as f64 * way.0 + (p.y - start.y) as f64 * way.1;
    let (a, b) = ends(other);
    let (low, high) = (along(a).min(along(b)), along(a).max(along(b)));
    high > 0.0 && low < start.distance(end)
}

/// From the clicked track to the line of another, to the left.
fn distance(base: &Base, other: &Track) -> f64 {
    let (start, _) = ends(&base.lines[0].track);
    across(start, base.way, ends(other).0)
}

fn across(from: Point, way: (f64, f64), at: Point) -> f64 {
    (at.x - from.x) as f64 * -way.1 + (at.y - from.y) as f64 * way.0
}

fn along_line(at: Point, start: Point, way: (f64, f64)) -> Point {
    let t = (at.x - start.x) as f64 * way.0 + (at.y - start.y) as f64 * way.1;
    Point::new(
        start.x + (way.0 * t).round() as i64,
        start.y + (way.1 * t).round() as i64,
    )
}

fn unit(a: Point, b: Point) -> (f64, f64) {
    let length = a.distance(b).max(1.0);
    ((b.x - a.x) as f64 / length, (b.y - a.y) as f64 / length)
}

pub(crate) fn ends(track: &Track) -> (Point, Point) {
    crate::route::ends(track)
}

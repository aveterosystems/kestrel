//! The places either side of tracks, a clearance from their edges.

use ecad_edit::Item;
use ecad_model::{LayerId, NetId, Point, Track, TrackShape, ViaKind};
use ecad_rules::{Constraint, Item as RuleItem};

use super::{NoStitch, ViaRows};
use crate::route::drill;
use crate::world::World;

/// Arcs are followed to within this.
const ARC_TOLERANCE: i64 = 1_000;
/// Kept beyond the clearance, so that rounding never brings a via too near.
const SPARE: f64 = 1_000.0;

/// Places at even steps no longer than the pitch along both sides of each chosen track.
pub(super) fn places(world: &World, chosen: &[Item], net: NetId, options: &ViaRows) -> Result<Vec<Point>, NoStitch> {
    let board = world.board();
    let tracks: Vec<&Track> = chosen
        .iter()
        .filter_map(|item| match item {
            Item::Track(n) => board.tracks.get(*n as usize),
            _ => None,
        })
        .collect();
    if tracks.is_empty() {
        return Err(NoStitch::NoTracks);
    }
    let mut places = Vec::new();
    for (n, track) in tracks.iter().enumerate() {
        let away = offset(world, track, net, options);
        let others = tracks.iter().enumerate().filter(|&(m, _)| m != n).map(|(_, t)| *t);
        let between = |p: Point| others.clone().any(|other| from_track(other, p) < away - SPARE);
        // shortcut: only places nearer another chosen track are left out, so two tracks wider apart than two
        // clearances and a via get a row between them; look at which side faces the other when pairs ask it.
        places.extend(sides(track, away, options.pitch).filter(|&p| !between(p)));
    }
    Ok(places)
}

/// How far the middle of a via is from the middle line of the track.
fn offset(world: &World, track: &Track, net: NetId, options: &ViaRows) -> f64 {
    let start = line(track)[0];
    let drill = drill(
        world,
        net,
        start,
        ViaKind::Through,
        (LayerId(0), LayerId(0)),
        options.size,
    );
    let via = drill.via(start);
    let clearance = world
        .rules()
        .ask(
            Constraint::Clearance,
            RuleItem::Via(&via),
            Some(RuleItem::Track(track)),
            Some(track.layer),
        )
        .min
        .unwrap_or(0);
    (track.width / 2 + clearance + via.size / 2) as f64 + SPARE
}

/// Places both sides of the middle line at `away`, at the corners and at even steps between.
fn sides(track: &Track, away: f64, pitch: i64) -> impl Iterator<Item = Point> + '_ {
    let points = line(track);
    let legs: Vec<(Point, Point)> = points.windows(2).map(|w| (w[0], w[1])).collect();
    legs.into_iter().flat_map(move |(a, b)| {
        let length = a.distance(b);
        let steps = (length / pitch.max(1) as f64).ceil().max(1.0) as usize;
        let (dx, dy) = (
            ((b.x - a.x) as f64) / length.max(1.0),
            ((b.y - a.y) as f64) / length.max(1.0),
        );
        (0..=steps).flat_map(move |i| {
            let t = length * i as f64 / steps as f64;
            let (x, y) = (a.x as f64 + dx * t, a.y as f64 + dy * t);
            [1.0, -1.0].map(|side| {
                Point::new(
                    (x - dy * away * side).round() as i64,
                    (y + dx * away * side).round() as i64,
                )
            })
        })
    })
}

fn line(track: &Track) -> Vec<Point> {
    match &track.shape {
        TrackShape::Line { start, end } => vec![*start, *end],
        TrackShape::Arc(arc) => arc.flatten(ARC_TOLERANCE),
    }
}

/// How far a place is from the middle line of a track.
fn from_track(track: &Track, p: Point) -> f64 {
    line(track)
        .windows(2)
        .map(|w| crate::teardrops::from_leg(w[0], w[1], p))
        .fold(f64::INFINITY, f64::min)
}

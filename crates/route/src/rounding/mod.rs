//! Turns the corners of laid tracks into arcs, and gives arcs another radius.
//!
//! - `corner`: a corner between two straight tracks, sharp or with an arc in it

mod corner;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_edit::{Command, Item, Laying, New};
use ecad_model::{Arc3, Nm, Point, Track, TrackShape};
use ecad_rules::ItemId;

use crate::own::OwnCopper;
use crate::room::Room;
use crate::route::ends;
use crate::shape::Corners;
use crate::tidy::{LONGEST, SHARP, TRIES};
use crate::tool::{Pen, Tool};
use crate::world::World;
pub(crate) use corner::Corner;

/// Arcs shorter than this along their legs are left out, so that the corner is sharp.
pub(crate) const SHORTEST: f64 = 1_000.0;

/// Corners with other arcs in them.
#[derive(Clone, Debug, Default)]
pub struct Reshaped {
    /// `None` when no corner had room.
    pub command: Option<Command>,
    pub done: usize,
    pub without_room: usize,
}

/// Rounds the sharp corners between some tracks. Without a radius each gets an arc like those of rounded corners that
/// are routed. With one, the arcs among the tracks get it as well, and none at all makes them sharp.
pub fn round_corners(world: &Arc<World>, tracks: &[u32], radius: Option<Nm>) -> Reshaped {
    let mut corners = Vec::new();
    if radius != Some(0) {
        corners = sharp_corners(world, tracks);
    }
    let Some(radius) = radius else {
        return reshape(world, &corners, |_, legs| {
            // Half of a leg is left for the corner at its other end.
            let longest = (legs[0].min(legs[1]) / 2.0).min(LONGEST);
            (0..TRIES as i32).map(|n| longest / 2_f64.powi(n)).collect()
        });
    };
    let is_arc = |n: &&u32| {
        world
            .board()
            .tracks
            .get(**n as usize)
            .is_some_and(|track| radius_of(track).is_some())
    };
    let arcs: Vec<u32> = tracks.iter().filter(is_arc).copied().collect();
    let round: Vec<Corner> = arcs.iter().filter_map(|&n| Corner::of_arc(own(world, n)?, n)).collect();
    let are_none = arcs.len() - round.len();
    corners.extend(round);
    let mut reshaped = reshape(world, &corners, |corner, _| vec![corner.length_for(radius as f64)]);
    reshaped.without_room += are_none;
    reshaped
}

/// The radius of an arc. `None` for a straight track.
pub fn radius_of(track: &Track) -> Option<Nm> {
    match track.shape {
        TrackShape::Arc(arc) => Some(arc.sweep()?.radius.round() as Nm),
        TrackShape::Line { .. } => None,
    }
}

/// Puts arcs into corners, with the first of the lengths along the legs that there is room for. `lengths` is given
/// how long the legs are.
fn reshape(world: &Arc<World>, corners: &[Corner], lengths: impl Fn(&Corner, [f64; 2]) -> Vec<f64>) -> Reshaped {
    let mut new = Bent::default();
    let mut rooms: Vec<Room> = Vec::new();
    let mut done = 0;
    for corner in corners {
        let at = rooms.iter().position(|room| *room.tool() == Tool::Track(corner.pen));
        let at = at.unwrap_or_else(|| {
            rooms.push(room_for(world, corner.pen, corners));
            rooms.len() - 1
        });
        let legs = new.legs(corner);
        let mut lengths = lengths(corner, legs).into_iter();
        let fits = |length: &f64| *length <= legs[0].min(legs[1]) + 1.0 && is_clear(&mut rooms[at], corner, *length);
        if let Some(length) = lengths.find(fits) {
            new.bend(corner, length);
            done += 1;
        }
    }
    Reshaped {
        command: (done > 0).then(|| new.command(world)),
        done,
        without_room: corners.len() - done,
    }
}

/// The room for a track among everything but the tracks at the corners.
pub(crate) fn room_for(world: &Arc<World>, pen: Pen, corners: &[Corner]) -> Room {
    let tracks = corners.iter().flat_map(|corner| {
        let legs = corner.legs.iter().filter_map(|leg| leg.track);
        legs.chain(corner.arc.map(|(n, _)| n))
    });
    Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive).without(tracks.map(ItemId::Track))
}

/// Whether there is room for the arc of so much of each leg, and for what the legs grow by.
pub(crate) fn is_clear(room: &mut Room, corner: &Corner, length: f64) -> bool {
    let arc = (length >= SHORTEST).then(|| corner.arc_of(length));
    let places = arc.map_or([corner.at; 2], |arc| [arc.start, arc.end]);
    let was = corner.arc.map_or(0.0, |(_, length)| length);
    let grows = was > length;
    let has_room = |(leg, to): (&corner::Leg, Point)| room.is_clear(leg.near, to);
    (!grows || corner.legs.iter().zip(places).all(has_room)) && arc.is_none_or(|arc| room.is_arc_clear(&arc))
}

/// Tracks with other corners.
#[derive(Default)]
pub(crate) struct Bent {
    /// Where straight tracks begin and end now.
    lines: HashMap<u32, (Point, Point)>,
    gone: HashSet<u32>,
    new: Vec<Track>,
}

impl Bent {
    /// How far it is from a corner to the other ends of its legs.
    pub fn legs(&self, corner: &Corner) -> [f64; 2] {
        corner.legs.map(|leg| {
            let line = leg.track.and_then(|n| self.lines.get(&n));
            let far = match line {
                Some(&(start, end)) if start == leg.near => end,
                Some(&(start, _)) => start,
                None => leg.far,
            };
            corner.at.distance(far)
        })
    }

    /// Puts an arc into a corner that takes so much of each leg.
    pub fn bend(&mut self, corner: &Corner, length: f64) {
        let arc = (length >= SHORTEST).then(|| corner.arc_of(length));
        let places = arc.map_or([corner.at; 2], |arc| [arc.start, arc.end]);
        for (leg, to) in corner.legs.iter().zip(places) {
            match leg.track {
                Some(n) => {
                    let (start, end) = self.lines.entry(n).or_insert((leg.near, leg.far));
                    *(if *start == leg.near { start } else { end }) = to;
                }
                None => self.new.extend(line(corner.pen, leg.near, to)),
            }
        }
        self.gone.extend(corner.arc.map(|(n, _)| n));
        self.new
            .extend(arc.map(|arc: Arc3| corner.pen.track(TrackShape::Arc(arc))));
    }

    pub fn tracks(&self, world: &World) -> Vec<Track> {
        let mut lines: Vec<_> = self.lines.iter().collect();
        lines.sort_unstable();
        let pen = |n: u32| corner::pen(&world.board().tracks[n as usize]);
        let lines = lines
            .into_iter()
            .filter_map(|(&n, &(start, end))| line(pen(n), start, end));
        lines.chain(self.new.iter().copied()).collect()
    }

    pub fn replaced(&self) -> Vec<Item> {
        let mut gone: Vec<u32> = self.lines.keys().chain(&self.gone).copied().collect();
        gone.sort_unstable();
        gone.into_iter().map(Item::Track).collect()
    }

    pub fn command(&self, world: &World) -> Command {
        Command::Route {
            what: Laying::Round,
            remove: self.replaced(),
            add: self.tracks(world).into_iter().map(New::Track).collect(),
        }
    }
}

/// Nothing where it has no length left.
fn line(pen: Pen, start: Point, end: Point) -> Option<Track> {
    (start.distance(end) > 1.0).then(|| pen.leg(start, end))
}

fn sharp_corners(world: &World, tracks: &[u32]) -> Vec<Corner> {
    let chosen: HashSet<u32> = tracks.iter().copied().collect();
    let mut corners = Vec::new();
    for &n in tracks {
        let Some(own) = own(world, n) else { continue };
        let track = own.track(n);
        if track.locked || !matches!(track.shape, TrackShape::Line { .. }) {
            continue;
        }
        let (start, end) = ends(track);
        let found = [start, end].into_iter().filter_map(|at| Corner::sharp(own, n, at));
        corners.extend(found.filter(|corner| {
            let other = corner.legs[1].track;
            // Each corner is found from both of its tracks.
            other.is_some_and(|m| n < m && chosen.contains(&m)) && SHARP.contains(&corner.turn().to_degrees())
        }));
    }
    corners
}

pub(crate) fn own(world: &World, n: u32) -> Option<OwnCopper<'_>> {
    let net = world.board().tracks.get(n as usize)?.net;
    Some(OwnCopper { world, net })
}

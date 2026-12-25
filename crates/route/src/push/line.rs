//! A line: tracks of one net and layer that run on from one to the next with nothing else joined between them.
//! Its ends stay where they are, unless the via they end on is pushed.

use ecad_model::{Point, Track, TrackShape};
use ecad_rules::ItemId;

use super::piece::Piece;
use crate::own::{OwnCopper, other_end};
use crate::route::{ends, only};
use crate::shape::Path;
use crate::tool::Pen;
use crate::world::World;

/// A line as it is now, and the tracks on the board that it was.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub pen: Pen,
    pub path: Path,
    pub tracks: Vec<u32>,
    /// Lines may push those of a lower rank, and go round the others.
    pub rank: u32,
}

/// More tracks than this in one line are not followed, so that one push does not look at a whole net.
const MOST_TRACKS: usize = 400;

impl Line {
    /// The line that a track is a part of. `None` when it cannot be moved: it is locked, curved, or runs on into
    /// one that is.
    pub fn of(world: &World, n: u32) -> Option<Self> {
        let first = &world.board().tracks[n as usize];
        if !is_movable(first) {
            return None;
        }
        let own = OwnCopper { world, net: first.net };
        let (start, end) = ends(first);
        let mut tracks = vec![n];
        let mut points = vec![start, end];
        // Forwards from the end, then backwards from the start.
        for forwards in [true, false] {
            loop {
                let (at, last) = match forwards {
                    true => (points[points.len() - 1], tracks[tracks.len() - 1]),
                    false => (points[0], tracks[0]),
                };
                let Some((next, to)) = runs_on(own, at, last) else {
                    break;
                };
                if tracks.contains(&next) || tracks.len() >= MOST_TRACKS {
                    break;
                }
                if !is_movable(own.track(next)) {
                    return None;
                }
                if forwards {
                    tracks.push(next);
                    points.push(to);
                } else {
                    tracks.insert(0, next);
                    points.insert(0, to);
                }
            }
        }
        Some(Self {
            pen: Pen {
                net: first.net,
                width: first.width,
                layer: first.layer,
            },
            path: Path::through(points),
            tracks,
            rank: 0,
        })
    }

    pub fn pieces(&self) -> impl Iterator<Item = Piece> + '_ {
        self.path.legs().map(|(a, b)| Piece::Leg(self.pen, a, b))
    }

    pub fn start(&self) -> Point {
        self.path.start().unwrap_or_default()
    }

    pub fn end(&self) -> Point {
        self.path.end().unwrap_or_default()
    }

    /// The tracks it is made of now.
    pub fn laid(&self) -> impl Iterator<Item = Track> + '_ {
        self.path.legs().map(|(a, b)| self.pen.leg(a, b))
    }
}

/// Whether the router may lay a track again elsewhere.
pub(super) fn is_movable(track: &Track) -> bool {
    !track.locked && matches!(track.shape, TrackShape::Line { .. })
}

/// The one track that goes on from the end of another, and where it leads. `None` where anything else is there.
fn runs_on(own: OwnCopper, at: Point, from: u32) -> Option<(u32, Point)> {
    let layer = own.track(from).layer;
    let there = own.at(at, only(layer), ItemId::Track(from));
    let [ItemId::Track(next)] = there[..] else { return None };
    let track = own.track(next);
    let to = other_end(track, at)?;
    // Where it only touches the end from the side, the two are not one line.
    let (a, b) = ends(track);
    (a == at || b == at).then_some((next, to))
}

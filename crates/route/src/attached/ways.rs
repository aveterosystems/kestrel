//! New ways for the tracks, clear of what stays, of what moves and of each other.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_edit::Item as Gone;
use ecad_model::{Board, LayerId, Nm, Point, Track, Via};
use ecad_rules::shape::{self, Outline};
use ecad_rules::{Constraint, Item, ItemId};

use super::frame::Frame;
use super::moving::Moving;
use super::tied::Tied;
use crate::drag::{Arm, cost, drills, plain_ways};
use crate::room::Room;
use crate::route::Mode;
use crate::shape::{Corners, Path};
use crate::tidy::price;
use crate::tool::{Pen, Tool};
use crate::world::World;

pub(super) struct Ways {
    world: Arc<World>,
    mode: Mode,
    moving: HashSet<ItemId>,
    /// What moves and what goes, which is not in the way where it is on the board.
    without: HashSet<ItemId>,
    /// The room among what stays, for each kind of track.
    stays: Vec<Room>,
    /// The room among what moves, where that was.
    moves: Vec<Room>,
}

/// New tracks, and how many had no room.
type Laid = (Vec<(Pen, Path)>, usize);

impl Ways {
    pub fn new(world: Arc<World>, moving: Moving, gone: &[Gone], mode: Mode) -> Self {
        let gone = gone.iter().filter_map(|&item| match item {
            Gone::Track(n) => Some(ItemId::Track(n)),
            Gone::Zone(n) => Some(ItemId::Zone(n)),
            _ => None,
        });
        Self {
            without: moving.ids.iter().copied().chain(gone).collect(),
            moving: moving.ids,
            stays: Vec::new(),
            moves: Vec::new(),
            world,
            mode,
        }
    }

    /// Lays every track to where its end is now.
    pub fn lay(&mut self, tied: &[&Tied], stays: &[Track], frame: &Frame) -> Laid {
        let first = self.lay_in_order(tied.iter().copied(), stays, frame);
        if first.1 == 0 {
            return first;
        }
        // One that was laid early may have taken the only way of another.
        let second = self.lay_in_order(tied.iter().rev().copied(), stays, frame);
        if second.1 < first.1 { second } else { first }
    }

    fn lay_in_order<'a>(&mut self, tied: impl Iterator<Item = &'a Tied>, stays: &[Track], frame: &Frame) -> Laid {
        let (rigid, others): (Vec<&Tied>, Vec<&Tied>) = tied.partition(|tied| tied.is_rigid);
        let mut beside = Beside::new(self.world.clone(), stays);
        let mut paths: Vec<(Pen, Path)> = Vec::new();
        for Tied { arm, .. } in rigid {
            let path = Path::through(arm.path.points().iter().map(|&p| frame.there(p)));
            beside.add(arm.pen, &path);
            paths.push((arm.pen, path));
        }
        let mut open = 0;
        for tied in others {
            match self.way(&tied.arm, frame.there(tied.from), frame, &beside) {
                Some(path) => {
                    beside.add(tied.arm.pen, &path);
                    paths.push((tied.arm.pen, path));
                }
                None => open += 1,
            }
        }
        (paths, open)
    }

    /// The best way that is clear, if there is one.
    fn way(&mut self, arm: &Arm, to: Point, frame: &Frame, beside: &Beside) -> Option<Path> {
        let cost = cost(&self.world, arm.pen, to, None);
        let price = |path: &Path| price(path.points(), arm.before, &cost, true, true);
        let mut plain = plain_ways(arm, to);
        plain.sort_by(|a, b| price(a).total_cmp(&price(b)));
        if self.mode == Mode::Mark {
            return plain.into_iter().next();
        }
        let mut detours = detours(arm, to, cost.turn as Nm / 2);
        detours.sort_by(|a, b| price(a).total_cmp(&price(b)));
        let mut all = plain.into_iter().chain(detours);
        all.find(|path| self.is_clear(arm.pen, path, frame, beside))
    }

    fn is_clear(&mut self, pen: Pen, path: &Path, frame: &Frame, beside: &Beside) -> bool {
        let layer = if frame.is_over {
            self.world.board().opposite(pen.layer)
        } else {
            pen.layer
        };
        path.legs().all(|(a, b)| self.stays_room(pen).is_clear(a, b))
            && beside.is_clear(pen, path)
            && path.legs().all(|(a, b)| {
                let room = self.moves_room(Pen { layer, ..pen });
                room.too_close(frame.back(a), frame.back(b)).is_empty()
            })
    }

    /// The board as it was.
    pub fn board(&self) -> &Board {
        self.world.board()
    }

    /// Whether a via that goes along has room among what stays.
    pub fn has_room(&self, via: &Via, at: Point) -> bool {
        drills(&self.world, via).into_iter().all(|drill| {
            let room = Room::new(self.world.clone(), Tool::Via(drill), Corners::FortyFive);
            room.without(self.without.iter().copied()).is_clear(at, at)
        })
    }

    fn stays_room(&mut self, pen: Pen) -> &mut Room {
        let (world, without) = (&self.world, &self.without);
        room_for(&mut self.stays, pen, || {
            new_room(world, pen).without(without.iter().copied())
        })
    }

    fn moves_room(&mut self, pen: Pen) -> &mut Room {
        let (world, moving) = (&self.world, &self.moving);
        room_for(&mut self.moves, pen, || {
            new_room(world, pen).only(moving.iter().copied())
        })
    }
}

/// Ways that leave the end straight for a while before they turn to where the track comes from, as past other pads.
fn detours(arm: &Arm, to: Point, step: Nm) -> Vec<Path> {
    const TURNS: [(Nm, Nm); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
    let far = (0..6).map(|n| step << n);
    let places = far.flat_map(|far| TURNS.map(|(x, y)| to + Point::new(x * far, y * far)));
    let ways = places.flat_map(|place| plain_ways(arm, place));
    let ways = ways.map(|way| Path::through(way.points().iter().copied().chain([to])));
    ways.filter(|way| way.sharp_corners() == 0).collect()
}

fn new_room(world: &Arc<World>, pen: Pen) -> Room {
    Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive)
}

fn room_for(rooms: &mut Vec<Room>, pen: Pen, make: impl FnOnce() -> Room) -> &mut Room {
    let at = rooms.iter().position(|room| *room.tool() == Tool::Track(pen));
    let at = at.unwrap_or_else(|| {
        rooms.push(make());
        rooms.len() - 1
    });
    &mut rooms[at]
}

/// The tracks that are laid already, which the next ones have to keep away from.
struct Beside {
    world: Arc<World>,
    tracks: Vec<(Track, Outline)>,
}

impl Beside {
    fn new(world: Arc<World>, stays: &[Track]) -> Self {
        let tracks = stays.iter().map(|&track| (track, shape::track(&track))).collect();
        Self { world, tracks }
    }

    fn add(&mut self, pen: Pen, path: &Path) {
        let new = path.legs().map(|(a, b)| pen.leg(a, b));
        self.tracks.extend(new.map(|track| (track, shape::track(&track))));
    }

    fn is_clear(&self, pen: Pen, path: &Path) -> bool {
        path.legs().all(|(a, b)| {
            let (track, outline) = (pen.leg(a, b), shape::track(&pen.leg(a, b)));
            let mut others = self
                .tracks
                .iter()
                .filter(|(other, _)| is_foreign(other, pen.net, pen.layer));
            others.all(|(other, theirs)| {
                let largest = self.world.rules().largest(Constraint::Clearance);
                if outline.nearest(theirs, largest as f64).is_none() {
                    return true;
                }
                let rules = self.world.rules();
                let two = (Item::Track(&track), Some(Item::Track(other)));
                let asked = rules.ask(Constraint::Clearance, two.0, two.1, Some(pen.layer)).least();
                // Whole nanometres cannot say exactly where a slanted leg is.
                outline.nearest(theirs, (asked - 1).max(0) as f64).is_none()
            })
        })
    }
}

fn is_foreign(track: &Track, net: ecad_model::NetId, layer: LayerId) -> bool {
    track.net != net && track.layer == layer
}

//! The stretches of one net on one layer, each with a better way if there is one.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_model::{LayerId, NetId, Point};

use super::better::Judge;
use super::joints::Joints;
use super::round::{Way, Work};
use super::stretch::{Stretch, beside, is_meander, stretches};
use crate::own::OwnCopper;
use crate::room::Room;
use crate::shape::Corners;
use crate::tool::Tool;

pub(super) struct Sheet {
    pub joints: Joints,
    pub changes: Vec<Change>,
    /// The stretches that there is nothing better for.
    pub settled: Vec<Way>,
}

/// A better way for a stretch, and for the straight tracks that it slid along.
pub(super) struct Change {
    pub way: Way,
    pub points: Vec<Point>,
    pub pieces: Vec<usize>,
    /// The new cut in a straight track, with a piece of it and its two ends. Each track has two of these in a row.
    pub trunks: Vec<(usize, [Point; 3])>,
    /// Where one other stretch goes on from it. Which way that goes counts for both.
    pub goes_on_at: Vec<Point>,
}

impl Change {
    /// Those of the stretch and of the tracks that it slid along.
    pub fn all_pieces(&self) -> impl Iterator<Item = usize> + '_ {
        let trunks = self.trunks.iter().map(|(piece, _)| *piece);
        self.pieces.iter().copied().chain(trunks)
    }
}

impl Work {
    /// Looks for a better way for every stretch, on all cores.
    pub(super) fn look(&self, is_stopped: &(dyn Fn() -> bool + Sync)) -> Vec<Sheet> {
        let mut tracks: BTreeMap<(NetId, LayerId), Vec<u32>> = BTreeMap::new();
        for (n, track) in (0..).zip(self.board().tracks.iter()) {
            if self.nets.contains(&track.net) {
                tracks.entry((track.net, track.layer)).or_default().push(n);
            }
        }
        let is_wanted = |n: &u32| self.about[*n as usize].is_chosen && !self.about[*n as usize].stays;
        tracks.retain(|_, tracks| tracks.iter().any(is_wanted));
        let tasks: Vec<_> = tracks.into_iter().collect();
        let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        std::thread::scope(|scope| {
            for _ in 0..cores.min(tasks.len()) {
                scope.spawn(|| {
                    while let Some(((net, layer), tracks)) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let sheet = self.sheet(*net, *layer, tracks, is_stopped);
                        if let Ok(mut done) = done.lock() {
                            done.push(((*net, *layer), sheet));
                        }
                    }
                });
            }
        });
        let mut done = done.into_inner().unwrap_or_default();
        done.sort_by_key(|(at, _)| *at);
        done.into_iter().map(|(_, sheet)| sheet).collect()
    }

    fn sheet(&self, net: NetId, layer: LayerId, tracks: &[u32], is_stopped: &(dyn Fn() -> bool + Sync)) -> Sheet {
        let world = &self.world;
        let own = OwnCopper { world, net };
        let joints = Joints::new(own, layer, tracks, |n| !self.about[n as usize].stays);
        let (mut changes, mut settled) = (Vec::new(), Vec::new());
        // One for each width, as they are costly to make.
        let mut rooms: BTreeMap<i64, Room> = BTreeMap::new();
        for stretch in stretches(&joints) {
            let is_chosen = stretch
                .pieces
                .iter()
                .any(|&piece| self.chosen_of(&joints, piece).is_some());
            let way = (stretch.pen, stretch.points.clone());
            if !is_chosen || is_stopped() || self.is_done(&way) || self.is_meant(own, &stretch) {
                continue;
            }
            let new_room = || Room::new(world.clone(), Tool::Track(stretch.pen), Corners::FortyFive).off_ties();
            let room = rooms.entry(stretch.pen.width).or_insert_with(new_room);
            room.leave_out(stretch.tracks(&joints));
            let mut judge = Judge {
                own,
                joints: &joints,
                stretch: &stretch,
                room,
            };
            match judge.better() {
                Some(points) => changes.push(Change {
                    trunks: slid(&joints, &stretch, &points),
                    goes_on_at: stretch.goes_on_at(),
                    way,
                    points,
                    pieces: stretch.pieces,
                }),
                None => settled.push(way),
            }
        }
        Sheet {
            joints,
            changes,
            settled,
        }
    }

    /// The first chosen track that a piece is of.
    pub(super) fn chosen_of(&self, joints: &Joints, piece: usize) -> Option<u32> {
        let mut tracks = joints.pieces[piece].tracks.iter().copied();
        tracks.find(|&track| self.about[track as usize].is_chosen)
    }

    /// Whether a stretch is drawn like that for a reason: to give the net its length, or to run beside another.
    fn is_meant(&self, own: OwnCopper, stretch: &Stretch) -> bool {
        if stretch.points.len() <= 2 {
            return false;
        }
        let mate = self.world.rules().pair(own.net).map(|pair| pair.other);
        let mut zones = self.board().zones.iter();
        let has_area = zones.any(|zone| zone.net == own.net && !zone.teardrop);
        let is_beside = || beside(own, stretch).is_some_and(|other| Some(other) == mate || has_area);
        is_meander(&stretch.points) || (mate.is_some() || has_area) && is_beside()
    }
}

/// The tracks that the ends of a stretch slid along, for its new way.
fn slid(joints: &Joints, stretch: &Stretch, points: &[Point]) -> Vec<(usize, [Point; 3])> {
    let was = [stretch.points.first(), stretch.points.last()];
    let is = [points.first(), points.last()];
    let mut trunks = Vec::new();
    for ((end, was), to) in stretch.ends.iter().zip(was).zip(is) {
        if let (true, Some(trunk), Some(&was), Some(&to)) = (was != to, end.trunk, was, to) {
            let far = trunk.map(|piece| {
                let [a, b] = joints.pieces[piece].ends.map(|knot| joints.knots[knot].at);
                if a == was { b } else { a }
            });
            trunks.extend(trunk.map(|piece| (piece, [far[0], to, far[1]])));
        }
    }
    trunks
}

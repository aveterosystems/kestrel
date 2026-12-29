//! Laying the changes of a round together, and which of them are too close to each other for that.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{Point, Track, TrackShape};
use ecad_rules::ItemId;

use super::joints::Joints;
use super::round::{About, At, Work};
use super::sheet::Sheet;
use crate::room::Room;
use crate::route::ends;
use crate::shape::Corners;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// The tracks of a board, with what is known of each.
struct Tracks<'a> {
    old: &'a Work,
    tracks: Vec<Track>,
    about: Vec<About>,
}

impl Work {
    /// The board with some of the changes, and those of them that are too close to one before them.
    pub(super) fn with(&self, sheets: &[Sheet], laid: &[At]) -> (Arc<World>, Vec<About>, HashSet<At>) {
        // The pieces that go, for each track that they are of.
        let mut gone: BTreeMap<u32, BTreeSet<At>> = BTreeMap::new();
        for &(n, m) in laid {
            for piece in sheets[n].changes[m].all_pieces() {
                for &track in &sheets[n].joints.pieces[piece].tracks {
                    gone.entry(track).or_default().insert((n, piece));
                }
            }
        }
        let mut now = Tracks::without(self, &gone);
        for (&track, pieces) in &gone {
            let Some(&(n, _)) = pieces.first() else { continue };
            let is_gone = |piece| pieces.contains(&(n, piece));
            for line in rest(&sheets[n].joints, track, self.start_of(track), is_gone) {
                now.add(track, &line);
            }
        }
        let mut new: Vec<(At, usize)> = Vec::new();
        for &(n, m) in laid {
            let (joints, change) = (&sheets[n].joints, &sheets[n].changes[m]);
            for trunk in change.trunks.chunks(2) {
                now.add(joints.pieces[trunk[0].0].tracks[0], &trunk[0].1);
            }
            let mut chosen = change.pieces.iter().filter_map(|&piece| self.chosen_of(joints, piece));
            if let Some(chosen) = chosen.next() {
                let start = now.tracks.len();
                now.add(chosen, &change.points);
                new.extend((start..now.tracks.len()).map(|track| ((n, m), track)));
            }
        }
        let world = Arc::new(self.world.with_tracks(now.tracks));
        let clashing = clashing(&world, &new);
        (world, now.about, clashing)
    }

    fn start_of(&self, track: u32) -> Point {
        ends(&self.board().tracks[track as usize]).0
    }
}

impl<'a> Tracks<'a> {
    fn without(old: &'a Work, gone: &BTreeMap<u32, BTreeSet<At>>) -> Self {
        let all = old.board().tracks.iter().zip(&old.about).zip(0..);
        let kept = all.filter(|(_, n)| !gone.contains_key(n));
        let (tracks, about) = kept.map(|((track, about), _)| (*track, *about)).unzip();
        Self { old, tracks, about }
    }

    /// Adds tracks along a line that are otherwise like an old one.
    fn add(&mut self, like: u32, points: &[Point]) {
        let track = self.old.board().tracks[like as usize];
        let about = self.old.about[like as usize];
        for leg in points.windows(2).filter(|leg| leg[0] != leg[1]) {
            let shape = TrackShape::Line {
                start: leg[0],
                end: leg[1],
            };
            self.tracks.push(Track {
                shape,
                src: None,
                ..track
            });
            self.about.push(About { from: None, ..about });
        }
    }
}

/// What is left of a track that starts at `at` once some of its pieces are gone, as lines.
fn rest(joints: &Joints, track: u32, mut at: Point, is_gone: impl Fn(usize) -> bool) -> Vec<[Point; 2]> {
    let mut rest: Vec<[Point; 2]> = Vec::new();
    let mut goes_on = false;
    for &piece in joints.of_track.get(&track).into_iter().flatten() {
        let [a, b] = joints.pieces[piece].ends.map(|knot| joints.knots[knot].at);
        let to = if a == at { b } else { a };
        let is_left = !is_gone(piece);
        match rest.last_mut().filter(|_| goes_on && is_left) {
            Some(line) => line[1] = to,
            None if is_left => rest.push([at, to]),
            None => {}
        }
        (at, goes_on) = (to, is_left);
    }
    rest
}

/// The changes with a new track that is too close to one of another change before it.
fn clashing(world: &Arc<World>, new: &[(At, usize)]) -> HashSet<At> {
    let owner: HashMap<ItemId, At> = new
        .iter()
        .map(|&(change, track)| (ItemId::Track(track as u32), change))
        .collect();
    let mut rooms: HashMap<Pen, Room> = HashMap::new();
    let mut clashing = HashSet::new();
    for &(change, track) in new {
        let track = &world.board().tracks[track];
        let pen = Pen {
            net: track.net,
            width: track.width,
            layer: track.layer,
        };
        let room = rooms.entry(pen).or_insert_with(|| {
            Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive).only(owner.keys().copied())
        });
        let (a, b) = ends(track);
        let hits = room.too_close(a, b).into_iter();
        let mut others = hits.filter_map(|thing| owner.get(&world.thing(thing).id));
        if others.any(|other| *other < change && !clashing.contains(other)) {
            clashing.insert(change);
        }
    }
    clashing
}

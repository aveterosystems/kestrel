//! Holds the tracks of a bus to the rules: each to what is on the board, and to every other track and via of the bus.

use ecad_model::Via;

use super::{BusRoute, End, Head, Run};
use crate::clash::Clash;
use crate::push::{Piece, Pushed, Pusher, apart, drill_of};
use crate::room::Room;
use crate::tool::{Pen, Tool};

/// How much may be looked at to push things aside for one move of the pointer.
const WORK: u64 = 24_000;

impl BusRoute {
    /// Whether every track and via of the head has room on the board and beside the others.
    pub(super) fn is_clear(&mut self, head: &Head) -> bool {
        let mut tracks = head.tracks.iter().zip(self.rooms.iter_mut());
        let has_room = tracks.all(|(track, room)| track.windows(2).all(|leg| room.is_clear(leg[0], leg[1])));
        has_room
            && vias_of(&head.to)
                .iter()
                .all(|via| self.via_room(via).is_clear(via.at, via.at))
            && self.is_apart(head)
    }

    /// Whether the head keeps from itself and from the runs before it, none of which is on the board yet.
    pub(super) fn is_apart(&self, head: &Head) -> bool {
        let new = self.pieces(&head.tracks, &self.run, &head.to);
        let old = self.fixed_pieces();
        new.iter().enumerate().all(|(n, piece)| {
            let others = new[n + 1..].iter().chain(&old);
            others.filter(|other| other.net() != piece.net()).all(|other| {
                let needed = apart(&self.world, piece, other);
                needed == 0.0 || piece.distance(other, needed - 3.0).is_none()
            })
        })
    }

    pub(super) fn clashes_of(&mut self, head: &Head) -> Vec<Clash> {
        let mut clashes = Vec::new();
        for (track, room) in head.tracks.iter().zip(self.rooms.iter_mut()) {
            for leg in track.windows(2) {
                clashes.extend(room.clashes(leg[0], leg[1]));
            }
        }
        for via in vias_of(&head.to) {
            clashes.extend(self.via_room(via).clashes(via.at, via.at));
        }
        crate::clash::worst_of_each(clashes)
    }

    /// What the tracks and vias push aside, on top of what `base` has.
    pub(super) fn push(&mut self, head: &Head, base: &Pushed) -> Option<Pushed> {
        let moving = self.pieces(&head.tracks, &self.run, &head.to);
        let fixed = self.fixed_pieces();
        let pusher = self
            .pusher
            .get_or_insert_with(|| Pusher::new(self.world.clone(), self.nets[0]));
        pusher.push(base, &fixed, &moving, WORK)
    }

    /// What the runs before have laid, which stays where it is.
    fn fixed_pieces(&self) -> Vec<Piece> {
        let runs = self.runs.iter();
        runs.flat_map(|run| self.pieces(&run.tracks, run, &run.to)).collect()
    }

    fn pieces(&self, tracks: &[Vec<ecad_model::Point>], run: &Run, to: &Option<End>) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for ((track, &net), &width) in tracks.iter().zip(&self.nets).zip(&run.lanes.widths) {
            let layer = run.layer;
            let pen = Pen { net, width, layer };
            pieces.extend(track.windows(2).map(|leg| Piece::Leg(pen, leg[0], leg[1])));
        }
        pieces.extend(vias_of(to).iter().map(Piece::via));
        pieces
    }

    /// The room for a via of this size and net, which is kept, as every move asks again.
    fn via_room(&mut self, via: &Via) -> &mut Room {
        let tool = Tool::Via(drill_of(via));
        let known = self.via_rooms.iter().position(|room| *room.tool() == tool);
        let at = known.unwrap_or_else(|| {
            let room = Room::new(self.world.clone(), tool, self.options.corners);
            self.via_rooms.push(room);
            self.via_rooms.len() - 1
        });
        &mut self.via_rooms[at]
    }
}

pub(super) fn vias_of(end: &Option<End>) -> &[Via] {
    match end {
        Some(End::Vias(vias)) => vias,
        _ => &[],
    }
}

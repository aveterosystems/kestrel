//! Pushing aside what is in the way of what is dragged. Where that cannot be done, it stays where it last could be.

use ecad_edit::Item;
use ecad_rules::ItemId;

use super::tracks::TrackDrag;
use crate::push::{Piece, Pushed, Pusher};

/// How much one move may look at while it pushes.
const WORK: u64 = 40_000;

impl TrackDrag {
    /// Pushes aside what the new tracks and via are too close to. False when that cannot be done.
    pub(super) fn push_aside(&mut self) -> bool {
        if !self.is_moved() {
            self.pushed = Pushed::default();
            return true;
        }
        let laid = self.own_laid();
        let tracks = laid.tracks.iter().filter_map(|track| match track.shape {
            ecad_model::TrackShape::Line { start, end } => Some(Piece::Leg(pen_of(track), start, end)),
            ecad_model::TrackShape::Arc(_) => None,
        });
        let drills = self.held.drills(&self.world).into_iter();
        let moving: Vec<Piece> = tracks.chain(drills.map(|drill| Piece::Via(drill, self.at))).collect();
        let taken = self.own_replaced().into_iter().filter_map(|item| match item {
            Item::Track(n) => Some(ItemId::Track(n)),
            Item::Via(n) => Some(ItemId::Via(n)),
            _ => None,
        });
        let base = Pushed::without(taken);
        let net = self.net();
        let pusher = self.pusher.get_or_insert_with(|| Pusher::new(self.world.clone(), net));
        match pusher.push(&base, &[], &moving, WORK) {
            Some(pushed) => {
                self.pushed = pushed;
                true
            }
            None => false,
        }
    }
}

fn pen_of(track: &ecad_model::Track) -> crate::tool::Pen {
    crate::tool::Pen {
        net: track.net,
        width: track.width,
        layer: track.layer,
    }
}

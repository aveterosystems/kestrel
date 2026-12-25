//! The first thing that a piece is too close to: on the board, pushed already, or what moves and what stays.

use ecad_rules::ItemId;

use super::piece::Piece;
use super::{Pushed, Pusher};
use crate::world::Kind;

/// What moves, and what is laid already and stays.
#[derive(Clone, Copy)]
pub(super) struct Drivers<'a> {
    pub fixed: &'a [Piece],
    pub moving: &'a [Piece],
}

impl Drivers<'_> {
    fn all(&self) -> impl Iterator<Item = &Piece> {
        self.fixed.iter().chain(self.moving)
    }
}

/// Whose pieces are looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Own {
    Drivers,
    Line(usize),
    Via(usize),
}

/// What a piece is too close to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hit {
    /// A thing of the board that is where it was.
    Thing(u32),
    Line(usize, Piece),
    Via(usize),
    /// What moves or stays, which nothing pushes.
    Driver(Piece),
}

/// Whole nanometres cannot say exactly where a slanted leg is, so a distance may lack this much.
const ROUNDING: f64 = 1.0;

impl Pusher {
    /// The first thing that one of `pieces` is too close to.
    pub(super) fn first_hit(&mut self, state: &Pushed, drivers: Drivers, pieces: &[Piece], own: Own) -> Option<Hit> {
        pieces.iter().find_map(|piece| self.hit_of(state, drivers, piece, own))
    }

    /// What one piece is too close to, things that cannot move first.
    pub(super) fn hit_of(&mut self, state: &Pushed, drivers: Drivers, piece: &Piece, own: Own) -> Option<Hit> {
        if own != Own::Drivers
            && let Some(driver) = drivers.all().find(|driver| self.too_near(piece, driver))
        {
            return Some(Hit::Driver(*driver));
        }
        for (n, line) in state.lines.iter().enumerate() {
            if own == Own::Line(n) || line.pen.net == piece.net() {
                continue;
            }
            if let Some(leg) = line.pieces().find(|leg| self.too_near(piece, leg)) {
                return Some(Hit::Line(n, leg));
            }
        }
        for (n, moved) in state.vias.iter().enumerate() {
            if own != Own::Via(n) && self.too_near(piece, &Piece::via(&moved.via)) {
                return Some(Hit::Via(n));
            }
        }
        self.thing_hit(state, piece)
    }

    /// Whether two pieces are too close.
    pub(super) fn too_near(&mut self, a: &Piece, b: &Piece) -> bool {
        self.looked_at += 1;
        let are_vias = matches!((a, b), (Piece::Via(..), Piece::Via(..)));
        if a.net() == b.net() && !are_vias {
            return false;
        }
        let need = self.apart(a, b);
        need > 0.0 && a.distance(b, need - ROUNDING).is_some()
    }

    /// A thing of the board, where it was, that the piece is too close to. Pads and the like first.
    fn thing_hit(&mut self, state: &Pushed, piece: &Piece) -> Option<Hit> {
        let (a, b) = piece.ends();
        let world = self.world.clone();
        let hits = self.room(piece.tool()).too_close(a, b);
        let mut hits: Vec<u32> = hits
            .into_iter()
            .filter(|&n| !state.gone.contains(&world.thing(n).id))
            .collect();
        let is_movable = |n: &u32| {
            let thing = world.thing(*n);
            thing.kind == Kind::Copper && matches!(thing.id, ItemId::Track(_) | ItemId::Via(_))
        };
        hits.sort_by_key(is_movable);
        hits.first().map(|&n| Hit::Thing(n))
    }
}

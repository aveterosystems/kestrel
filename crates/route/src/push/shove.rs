//! The push, one thing at a time: whatever has moved is looked at again until nothing is too close any more.
//!
//! Ported from `SHOVE::shoveMainLoop` and `SHOVE::ShoveObstacleLine` in KiCad's `pcbnew/router/pns_shove.cpp`.
//! Copyright (C) 2013-2014 CERN, Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Point;
use ecad_rules::ItemId;

use super::hits::{Drivers, Hit, Own};
use super::line::Line;
use super::piece::Piece;
use super::walk::walk;
use super::{Pushed, Pusher};
use crate::room::Obstacle;
use crate::shape::{Corners, Path, around};
use crate::tool::Tool;

/// The rank of what moves, above everything it can push.
const TOP: u32 = 1_000_000;

/// More things to look at than this in one push, and it is given up.
const MOST_STEPS: usize = 300;

/// Rings are this much further out, so that rounding to whole nanometres never brings a line too close.
pub(super) const MARGIN: f64 = 10.0;

/// Something that can be pushed.
enum Target {
    Line(Line),
    Via(u32),
    Moved(Own),
}

impl Pusher {
    /// Pushes everything aside that `moving` is too close to, starting from what `base` has pushed already.
    /// `fixed` stays where it is and is kept clear of. `None` when something that cannot be pushed or gone round
    /// is in the way, or when that takes more than `most_work`.
    pub fn push(&mut self, base: &Pushed, fixed: &[Piece], moving: &[Piece], most_work: u64) -> Option<Pushed> {
        let mut state = base.clone();
        state.lines.iter_mut().for_each(|line| line.rank = 0);
        state.vias.iter_mut().for_each(|via| via.rank = 0);
        let drivers = Drivers { fixed, moving };
        let start = self.work();
        let mut stack = vec![Own::Drivers];
        let mut steps = 0;
        while let Some(current) = stack.pop() {
            steps += 1;
            if steps > MOST_STEPS || self.work() - start > most_work {
                return None;
            }
            let pieces = pieces_of(&state, drivers, current);
            let Some(hit) = self.first_hit(&state, drivers, &pieces, current) else {
                continue;
            };
            stack.push(current);
            let rank = rank_of(&state, current);
            match (self.target(&state, hit, rank), current) {
                (Some(target), _) => {
                    stack.extend(self.shove(&mut state, drivers, target, &pieces, rank.saturating_sub(1))?)
                }
                (None, Own::Line(n)) => self.go_round(&mut state, drivers, n, hit)?,
                (None, _) => return None,
            }
        }
        self.smooth(&mut state, drivers);
        Some(state)
    }

    /// What a hit is, if it may be pushed by something of this rank.
    fn target(&self, state: &Pushed, hit: Hit, rank: u32) -> Option<Target> {
        match hit {
            Hit::Driver(_) => None,
            Hit::Line(n, _) => (state.lines[n].rank < rank).then_some(Target::Moved(Own::Line(n))),
            Hit::Via(n) => (state.vias[n].rank < rank).then_some(Target::Moved(Own::Via(n))),
            Hit::Thing(n) => {
                let thing = self.world.thing(n);
                if thing.net == self.net {
                    return None;
                }
                match thing.id {
                    ItemId::Track(t) => Line::of(&self.world, t).map(Target::Line),
                    ItemId::Via(v) if self.can_move_via(v) => Some(Target::Via(v)),
                    _ => None,
                }
            }
        }
    }

    /// Pushes one thing away from `pushers`. What has moved because of it, to be looked at next.
    fn shove(
        &mut self,
        state: &mut Pushed,
        drivers: Drivers,
        target: Target,
        pushers: &[Piece],
        rank: u32,
    ) -> Option<Vec<Own>> {
        let own = match target {
            Target::Line(line) => Own::Line(state.add_line(line)),
            Target::Via(n) => Own::Via(state.add_via(n, self.world.board().vias[n as usize].clone())),
            Target::Moved(own) => own,
        };
        match own {
            Own::Line(n) => self.shove_line(state, drivers, n, pushers, rank),
            Own::Via(n) => self.push_via(state, n, pushers, rank),
            Own::Drivers => None,
        }
    }

    /// Takes a line round every piece that pushes it, on the side where that is shorter and leaves it clear.
    fn shove_line(
        &mut self,
        state: &mut Pushed,
        drivers: Drivers,
        n: usize,
        pushers: &[Piece],
        rank: u32,
    ) -> Option<Vec<Own>> {
        let line = &state.lines[n];
        let leg = line.pieces().next()?;
        let rings: Vec<Vec<Point>> = pushers
            .iter()
            .map(|pusher| around(&pusher.rounds(self.apart(pusher, &leg) + MARGIN), Corners::FortyFive))
            .collect();
        let ways = [true, false].map(|forwards| {
            rings
                .iter()
                .try_fold(line.path.clone(), |path, ring| walk(&path, ring, forwards))
        });
        let is_clear = |this: &mut Self, path: &Path| {
            let legs = path.legs().map(|(a, b)| Piece::Leg(line.pen, a, b));
            legs.collect::<Vec<_>>()
                .iter()
                .all(|leg| pushers.iter().all(|p| !this.too_near(leg, p)))
        };
        let ways: Vec<Path> = ways.into_iter().flatten().filter(|path| is_clear(self, path)).collect();
        let best = self.best(state, drivers, n, ways, rank)?;
        let line = &mut state.lines[n];
        (line.path, line.rank) = (best, rank);
        Some(vec![Own::Line(n)])
    }

    /// Takes a line round something that it cannot push.
    fn go_round(&mut self, state: &mut Pushed, drivers: Drivers, n: usize, hit: Hit) -> Option<()> {
        let line = &state.lines[n];
        let pen = line.pen;
        let ring: Vec<Point> = match hit {
            Hit::Thing(thing) => self
                .room(Tool::Track(pen))
                .ring(Obstacle::Thing(thing), line.start())
                .to_vec(),
            Hit::Driver(piece) | Hit::Line(_, piece) => self.ring_round(&piece, &line.pieces().next()?),
            Hit::Via(v) => self.ring_round(&Piece::via(&state.vias[v].via), &line.pieces().next()?),
        };
        let line = &state.lines[n];
        let ways: Vec<Path> = [true, false]
            .into_iter()
            .filter_map(|forwards| walk(&line.path, &ring, forwards))
            .filter(|path| *path != line.path)
            .collect();
        let rank = line.rank;
        let best = self.best(state, drivers, n, ways, rank)?;
        state.lines[n].path = best;
        Some(())
    }

    fn ring_round(&mut self, piece: &Piece, leg: &Piece) -> Vec<Point> {
        around(&piece.rounds(self.apart(piece, leg) + MARGIN), Corners::FortyFive)
    }

    /// The way for a line that runs into nothing it cannot push, or else the shortest.
    fn best(&mut self, state: &Pushed, drivers: Drivers, n: usize, ways: Vec<Path>, rank: u32) -> Option<Path> {
        let pen = state.lines[n].pen;
        let mut priced: Vec<(bool, f64, Path)> = ways
            .into_iter()
            .map(|path| {
                let legs: Vec<Piece> = path.legs().map(|(a, b)| Piece::Leg(pen, a, b)).collect();
                let hit = self.first_hit(state, drivers, &legs, Own::Line(n));
                let is_stuck = hit.is_some_and(|hit| self.target(state, hit, rank).is_none());
                (is_stuck, path.length(), path)
            })
            .collect();
        priced.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal));
        priced.into_iter().next().map(|(_, _, path)| path)
    }
}

fn pieces_of(state: &Pushed, drivers: Drivers, own: Own) -> Vec<Piece> {
    match own {
        Own::Drivers => drivers.moving.to_vec(),
        Own::Line(n) => state.lines[n].pieces().collect(),
        Own::Via(n) => vec![Piece::via(&state.vias[n].via)],
    }
}

fn rank_of(state: &Pushed, own: Own) -> u32 {
    match own {
        Own::Drivers => TOP,
        Own::Line(n) => state.lines[n].rank,
        Own::Via(n) => state.vias[n].rank,
    }
}

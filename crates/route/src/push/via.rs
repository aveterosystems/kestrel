//! Moving a via out of the way, and the ends of the lines on it with it.
//!
//! Ported from `SHOVE::pushOrShoveVia` in KiCad's `pcbnew/router/pns_shove.cpp`.
//! Copyright (C) 2013-2014 CERN, Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{Nm, Point, Via};
use ecad_rules::ItemId;

use super::hits::Own;
use super::line::Line;
use super::piece::Piece;
use super::shove::MARGIN;
use super::{Pushed, Pusher};
use crate::own::OwnCopper;
use crate::shape::{Corners, Heading, Path, on_leg, unit};

/// A via is moved at most this many times for one push, once for each piece it is too close to.
const MOST_MOVES: usize = 4;

impl Pusher {
    /// Whether a via of the board may move: it is not locked, and only tracks that can move are joined to it.
    ///
    // shortcut: one that differs from layer to layer or is machined stays, until pieces can have a look for each layer.
    pub(super) fn can_move_via(&self, n: u32) -> bool {
        let via = &self.world.board().vias[n as usize];
        let own = OwnCopper {
            world: &self.world,
            net: via.net,
        };
        let joined = own.at(via.at, self.world.copper(), ItemId::Via(n));
        let is_movable = |item: &ItemId| matches!(*item, ItemId::Track(t) if Line::of(&self.world, t).is_some());
        let is_plain = via.others.is_empty() && via.machining.is_none();
        !via.locked && is_plain && joined.iter().all(is_movable)
    }

    /// Moves a via just far enough from each piece that pushes it, and drags its lines along.
    pub(super) fn push_via(&mut self, state: &mut Pushed, n: usize, pushers: &[Piece], rank: u32) -> Option<Vec<Own>> {
        let old = state.vias[n].via.clone();
        let mut via = old.clone();
        for _ in 0..MOST_MOVES {
            let Some(pusher) = pushers.iter().find(|pusher| self.too_near(pusher, &Piece::via(&via))) else {
                break;
            };
            let need = self.apart(pusher, &Piece::via(&via)) + MARGIN;
            via.at = away_from(pusher, via.at, need);
        }
        if pushers.iter().any(|pusher| self.too_near(pusher, &Piece::via(&via))) {
            return None;
        }
        let new = via.at;
        (state.vias[n].via, state.vias[n].rank) = (via, rank);
        let lines = self.lines_at(state, &old, state.vias[n].n);
        for &line in &lines {
            drag_end(&mut state.lines[line], old.at, new);
            state.lines[line].rank = rank;
        }
        Some(
            std::iter::once(Own::Via(n))
                .chain(lines.into_iter().map(Own::Line))
                .collect(),
        )
    }

    /// The lines that end on a via, which are all pushed with it.
    fn lines_at(&self, state: &mut Pushed, via: &Via, n: u32) -> Vec<usize> {
        let ends_there = |line: &Line| line.pen.net == via.net && (line.start() == via.at || line.end() == via.at);
        let mut lines: Vec<usize> = (0..state.lines.len())
            .filter(|&l| ends_there(&state.lines[l]))
            .collect();
        let own = OwnCopper {
            world: &self.world,
            net: via.net,
        };
        for item in own.at(via.at, self.world.copper(), ItemId::Via(n)) {
            let ItemId::Track(t) = item else { continue };
            if state.gone.contains(&item) {
                continue;
            }
            if let Some(line) = Line::of(&self.world, t) {
                lines.push(state.add_line(line));
            }
        }
        lines
    }
}

/// Where a via has to go to be `need` from the middle of a piece, straight away from it.
fn away_from(pusher: &Piece, at: Point, need: f64) -> Point {
    let (a, b) = pusher.ends();
    let near = on_leg(at, a, b);
    let (dx, dy) = match near == at {
        // Right on its middle line, so square to it.
        true if a != b => {
            let (x, y) = unit(a, b);
            (-y, x)
        }
        true => (1.0, 0.0),
        false => unit(near, at),
    };
    near + Point::new((dx * need).round() as Nm, (dy * need).round() as Nm)
}

/// The line with its end at `old` moved to `new`, with a corner where it would no longer be at 45 degrees.
fn drag_end(line: &mut Line, old: Point, new: Point) {
    let mut points = line.path.points().to_vec();
    let is_start = points.first() == Some(&old) && points.last() != Some(&old);
    if is_start {
        points.reverse();
    }
    if points.len() < 2 || points.last() != Some(&old) {
        return;
    }
    let before = points[points.len() - 2];
    points.pop();
    let going = Heading::of(before, old);
    let ways = Corners::FortyFive.ways(before, new).into_iter().flatten();
    let mut ways: Vec<_> = ways.collect();
    ways.sort_by_key(|way| way.headings().is_none_or(|(first, _)| first != going));
    if let Some(way) = ways.first() {
        points.extend(way.corner);
    }
    points.push(new);
    if is_start {
        points.reverse();
    }
    line.path = Path::through(points);
}

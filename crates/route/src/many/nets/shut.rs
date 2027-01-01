//! Pads that nothing can lead to, whatever else is laid, and what is round them. They are told at once and left out,
//! as no price and no other order of the nets would help them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ecad_connect::ItemId as Joined;
use ecad_model::{Nm, Point};
use ecad_rules::ItemId;

use crate::many::bargain::rounds::{Most, Net, Try};
use crate::many::board::grid::{Place, WAYS};
use crate::many::board::ground::Ground;
use crate::many::nets::task::{Piece, named};
use crate::many::search::field::Field;
use crate::many::search::join::Limits;
use crate::many::search::prices::Prices;
use crate::many::search::seek::{Errand, Spots};
use crate::many::widths::chain::Necks;
use crate::room::Room;
use crate::shape::Corners;
use crate::tool::Tool;
use crate::world::World;

/// Why a connection has no way at all.
#[derive(Clone, Debug, PartialEq)]
pub struct ShutIn {
    /// The pad that nothing can lead to.
    pub pad: ItemId,
    /// What is round it, that with the most of it first.
    pub by: Vec<ItemId>,
    /// The narrowest track there may be, how far it has to keep away, and the smallest via.
    pub width: Nm,
    pub clearance: Nm,
    pub via: Nm,
}

/// A pad with more room round it than this isn't shut in by what is beside it.
const AROUND: Nm = 6_000_000;
/// So many things round a pad are named.
const NAMED: usize = 3;

/// The pieces that are not part of a task.
#[derive(Default)]
pub(in crate::many) struct LeftOut {
    pub count: usize,
    /// Why, for those that have something to blame.
    pub why: Vec<ShutIn>,
    /// Whether some of them can be joined to each other, which is for the next pass.
    pub may_join: bool,
}

/// Takes the pieces that are open after the first round out of the task.
pub(in crate::many) fn leave_out(world: &Arc<World>, ground: &mut Ground, start: &mut [Net]) -> LeftOut {
    let open: Vec<usize> = (0..start.len()).filter(|&n| !start[n].open.is_empty()).collect();
    if open.is_empty() {
        return LeftOut::default();
    }
    // Where it can go at all is asked, so prices don't matter.
    let prices = Prices {
        layers: vec![1.0; ground.grid.layers.len()],
        askew: 1.0,
        ..Prices::default()
    };
    let mut look = Try::new(ground, prices, Most::ANY);
    let (mut why, mut may_join) = (Vec::new(), false);
    let mut gone = Vec::new();
    for &n in &open {
        let (most, has_groups) = look.most_together(n, &start[n].open);
        may_join |= has_groups;
        let pieces = 0..look.ground.lines[n].pieces.len();
        let out: Vec<usize> = pieces.filter(|piece| !most.contains(piece)).collect();
        why.extend(out.iter().filter_map(|&piece| look.why(world, n, piece, &most)));
        // The most may still be the ones that are shut in, with all others further apart.
        why.extend(most.first().and_then(|&piece| look.why(world, n, piece, &out)));
        gone.push(out);
    }
    let count = gone.iter().map(Vec::len).sum();
    for (n, out) in open.into_iter().zip(gone) {
        if out.contains(&0) {
            start[n].ways.clear();
        }
        let mut at = 0;
        ground.lines[n].pieces.retain(|_| {
            at += 1;
            !out.contains(&(at - 1))
        });
        ground.lines[n].note_pieces();
        start[n].open.clear();
    }
    LeftOut { count, why, may_join }
}

impl Try<'_> {
    /// The most pieces of a net that can be joined to each other. These may be among those that nothing joins to the
    /// first, when it is that one that is shut in. Also whether any of the others can be joined.
    fn most_together(&mut self, n: usize, open: &[usize]) -> (Vec<usize>, bool) {
        let count = self.ground.lines[n].pieces.len();
        let mut most: Vec<usize> = (0..count).filter(|piece| !open.contains(piece)).collect();
        let (mut left, mut groups) = (open.to_vec(), usize::from(most.len() > 1));
        while left.len() > 1 {
            let open = self.search().some(n, left.clone(), Limits::default()).open;
            left.retain(|piece| !open.contains(piece));
            groups += usize::from(left.len() > 1);
            if left.len() > most.len() {
                most = left;
            }
            left = open;
        }
        (most, groups > 1)
    }

    /// What is between a piece of a net and others of it. `None` when there is much room round it.
    fn why(&mut self, world: &Arc<World>, n: usize, piece: usize, others: &[usize]) -> Option<ShutIn> {
        let line = &self.ground.lines[n];
        let piece = &line.pieces[piece];
        let pad = piece.items.iter().find(|item| matches!(item, Joined::Pad { .. }))?;
        let mut to = Spots::default();
        others.iter().for_each(|&other| to.add(&line.pieces[other]));
        let near = self.round_it(n, piece, &to)?;
        let (own, brushes) = (&line.own, &self.ground.brushes);
        let grid = &self.ground.grid;
        let mut rooms: BTreeMap<usize, Room> = BTreeMap::new();
        let mut hits: BTreeMap<ItemId, (usize, Nm)> = BTreeMap::new();
        let mut width = Nm::MAX;
        for (layer, at) in near {
            let pen = brushes.tracks[own.track(true)].pen(layer, &grid.layers, own.net);
            width = width.min(pen.width);
            let room = rooms
                .entry(layer)
                .or_insert_with(|| Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive));
            for clash in room.clashes(at, at) {
                let Some(item) = clash.item else { continue };
                let (count, wanted) = hits.entry(item).or_default();
                (*count, *wanted) = (*count + 1, clash.wanted.max(*wanted));
            }
        }
        let mut hits: Vec<_> = hits.into_iter().collect();
        hits.sort_by_key(|&(item, (count, _))| (std::cmp::Reverse(count), item));
        hits.truncate(NAMED);
        Some(ShutIn {
            pad: named(*pad)?,
            clearance: hits.iter().map(|(_, (_, wanted))| *wanted).max()?,
            by: hits.into_iter().map(|(item, _)| item).collect(),
            width,
            via: brushes.vias[own.via(true)].drill.size,
        })
    }

    /// The places just out of reach from a piece, by layer. `None` when what can be reached goes on and on.
    fn round_it(&mut self, n: usize, piece: &Piece, others: &Spots) -> Option<Vec<(usize, Point)>> {
        let ground = self.ground;
        let (line, grid) = (&ground.lines[n], &ground.grid);
        if piece.starts.is_empty() {
            let layers = 0..grid.layers.len();
            return Some(layers.flat_map(|n| piece.at.iter().map(move |&at| (n, at))).collect());
        }
        // Then it is all the others that nothing can lead to.
        if others.places.is_empty() && others.pours.is_empty() {
            return None;
        }
        let window = grid.round(piece.starts.iter().copied());
        let window = window.grown((AROUND / grid.step) as i32, grid);
        let field = Field {
            grid,
            walls: &ground.walls,
            pours: &ground.pours,
            kept: &ground.kept,
            via_lines: &ground.via_lines,
            pitches: &ground.pitches,
            rows: &ground.rows,
            traffic: &self.traffic,
            prices: &self.prices,
            own: None,
        };
        let errand = Errand {
            line,
            necks: &Necks::default(),
            from: &piece.starts,
            to: others,
            window,
            pressure: None,
            most: f32::MAX,
            most_work: u64::MAX,
            is_careful: false,
            keep_off: &[],
            no_vias: &ground.walls.own_vias[n],
            near_pads: &[],
        };
        if self.seeker.find(&field, &errand).is_some() {
            return None;
        }
        let inside = |layer: usize, x: i32, y: i32| self.seeker.was_reached(grid, grid.place(layer, x, y));
        let mut round: BTreeSet<Place> = BTreeSet::new();
        for (layer, y, x) in (0..grid.layers.len()).flat_map(|layer| {
            let rows = window.top..=window.bottom;
            rows.flat_map(move |y| (window.left..=window.right).map(move |x| (layer, y, x)))
        }) {
            if !inside(layer, x, y) {
                continue;
            }
            for (x, y) in WAYS[..4].iter().map(|(dx, dy)| (x + dx, y + dy)) {
                if !grid.holds(x, y) {
                    continue;
                }
                if !window.has(x, y) {
                    return None;
                }
                if !inside(layer, x, y) {
                    round.insert(grid.place(layer, x, y));
                }
            }
        }
        let at = |place: Place| (grid.split(place).0, grid.point_of(place));
        Some(round.into_iter().map(at).collect())
    }
}

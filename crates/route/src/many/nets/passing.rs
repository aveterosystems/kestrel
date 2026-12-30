//! Nets that pass a part before they go on, such as the protection at a connector.
//!
//! What comes in is joined to the part first. All else then starts at the part's own pads and keeps off the tracks that
//! came in, so that nothing branches off before the part.

use std::collections::HashSet;

use ecad_model::NetId;
use ecad_rules::{ItemId, Rules};

use crate::many::bargain::rounds::Net;
use crate::many::board::grid::{Grid, Place};
use crate::many::nets::task::{Line, Piece, inside, named};
use crate::many::search::join::{Limits, Search};
use crate::many::search::seek::Spots;
use crate::many::search::way::Way;

/// A net that passes a part before it goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passing {
    pub net: NetId,
    /// The pads that it comes in at.
    pub from: Vec<ItemId>,
    /// The pads of the part that it passes.
    pub through: Vec<ItemId>,
}

/// The same for one line of the task.
#[derive(Clone, Debug)]
pub(in crate::many) struct Passed {
    from: Vec<ItemId>,
    through: Vec<ItemId>,
    /// The places in the pads that it comes in at, and in those that it passes, each in order.
    entry: Vec<Place>,
    places: Vec<Place>,
}

impl Passed {
    /// `None` where an area joins the net wherever its pads are.
    pub fn of(passing: &[Passing], net: NetId, pieces: &[Piece], rules: &Rules, grid: &Grid) -> Option<Self> {
        let own = passing.iter().find(|passing| passing.net == net)?;
        if pieces.iter().any(|piece| !piece.pours.is_empty()) {
            return None;
        }
        let board = rules.board();
        let in_pads = |pads: &[ItemId]| {
            let mut places = Vec::new();
            for pad in pads.iter().filter_map(|pad| pad.find(board)) {
                for (n, &layer) in grid.layers.iter().enumerate() {
                    if pad.layers(board).contains(layer) {
                        places.extend(inside(grid, n, &rules.outline(pad, layer)));
                    }
                }
            }
            places.retain(|place| pieces.iter().any(|piece| piece.places.binary_search(place).is_ok()));
            places.sort_unstable();
            places.dedup();
            places
        };
        let places = in_pads(&own.through);
        (!places.is_empty()).then(|| Self {
            from: own.from.clone(),
            through: own.through.clone(),
            entry: in_pads(&own.from),
            places,
        })
    }

    /// The pieces that come in, those with the part, and all others. `None` where there is nothing to keep apart: only
    /// one side is left to join, or both are joined already.
    fn split(&self, pieces: &[Piece]) -> Option<Sides> {
        let mut sides = Sides::default();
        for (n, piece) in pieces.iter().enumerate() {
            let pads = || {
                let named = piece.items.iter().filter_map(|&item| named(item));
                named.filter(|id| matches!(id, ItemId::Pad(..)))
            };
            let comes_in = pads().any(|pad| self.from.contains(&pad));
            if !pads().any(|pad| self.through.contains(&pad)) {
                if comes_in { &mut sides.coming } else { &mut sides.behind }.push(n);
                continue;
            }
            sides.at.push(n);
            sides.has_come |= comes_in;
            sides.goes_on |= pads().any(|pad| !self.from.contains(&pad) && !self.through.contains(&pad));
        }
        let comes = !sides.coming.is_empty() || sides.has_come && !sides.goes_on;
        let is_split = comes && (sides.goes_on || !sides.behind.is_empty());
        is_split.then_some(sides)
    }
}

/// The pieces of a net by where they are along it, by their places in the line.
#[derive(Default)]
struct Sides {
    coming: Vec<usize>,
    at: Vec<usize>,
    behind: Vec<usize>,
    /// Whether what comes in is joined to the part already.
    has_come: bool,
    /// Whether what is behind it is.
    goes_on: bool,
}

impl Search<'_> {
    /// Joins a net up to the part that it passes, and then all else from there. `None` when it passes nothing.
    pub(in crate::many) fn passing(&mut self, n: usize, mut limits: Limits) -> Option<Net> {
        let line = &self.ground.lines[n];
        let passed = line.passed.as_ref()?;
        let sides = passed.split(&line.pieces)?;
        let of = |pieces: &[usize]| pieces.iter().map(|&piece| &line.pieces[piece]).collect::<Vec<&Piece>>();
        let grid = self.ground.grid.clone();
        let is_start = |place: &Place| {
            line.pieces
                .iter()
                .any(|piece| piece.starts.binary_search(place).is_ok())
        };
        let spots = |places: &[Place]| {
            let places: Vec<Place> = places.iter().copied().filter(is_start).collect();
            let at = places.iter().map(|&place| grid.point_of(place)).collect();
            let pours = Vec::new();
            (Spots { places, pours }, at)
        };
        let mut net = if sides.goes_on {
            let joined = of(&sides.at);
            let is_joined = |place: &&Place| joined.iter().any(|piece| piece.places.binary_search(place).is_ok());
            let mut pads = passed.places.clone();
            pads.extend(passed.entry.iter().filter(is_joined));
            pads.sort_unstable();
            let keep_off = self.beside(line, &joined, &[], &pads);
            self.grow(n, Net::default(), spots(&pads), sides.coming.clone(), limits, &keep_off)
        } else {
            self.some(n, [&sides.coming[..], &sides.at].concat(), limits)
        };
        if !net.open.is_empty() {
            net.open.extend(sides.behind);
            return Some(net);
        }
        limits.most -= self.price_of(n, &net.ways);
        let mut came = of(&sides.coming);
        let (mut from, at) = spots(&passed.places);
        if sides.goes_on {
            of(&sides.at).into_iter().for_each(|piece| from.add(piece));
        } else {
            came.extend(of(&sides.at));
        }
        let keep_off = self.beside(line, &came, &net.ways, &passed.places);
        Some(self.grow(n, net, (from, at), sides.behind, limits, &keep_off))
    }

    /// Where another track of the net would touch the copper that came in, but for the pads that it passes.
    fn beside(&self, line: &Line, came: &[&Piece], ways: &[Way], pads: &[Place]) -> Vec<Place> {
        let grid = &self.ground.grid;
        let of_ways = ways.iter().flat_map(Way::places);
        let of_vias = ways
            .iter()
            .flat_map(|way| way.vias(grid))
            .flat_map(|(spot, _)| (0..grid.layers.len()).map(move |layer| spot + (layer * grid.sheet()) as Place));
        let of_pieces = came.iter().flat_map(|piece| piece.places.iter().copied());
        let is_pad = |place: &Place| pads.binary_search(place).is_ok();
        let copper: HashSet<Place> = of_ways
            .chain(of_vias)
            .chain(of_pieces)
            .filter(|place| !is_pad(place))
            .collect();
        let far = (line.usual / grid.step) as i32 + 1;
        let round: Vec<(i32, i32)> = (-far..=far)
            .flat_map(|y| (-far..=far).map(move |x| (x, y)))
            .filter(|(x, y)| x * x + y * y <= far * far)
            .collect();
        let near = copper.into_iter().flat_map(|place| {
            let (layer, x, y) = grid.split(place);
            let beside = round.iter().map(move |(dx, dy)| (x + dx, y + dy));
            beside
                .filter(|&(x, y)| grid.holds(x, y))
                .map(move |(x, y)| grid.place(layer, x, y))
        });
        let near: HashSet<Place> = near.filter(|place| !is_pad(place)).collect();
        near.into_iter().collect()
    }
}

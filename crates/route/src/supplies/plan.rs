//! The area of one net: first the ways between the pads with most current, then as wide as it is wanted.

use std::{cmp::Reverse, collections::BTreeSet};

use ecad_model::{LayerId, MM, Nm};

use super::cells::{CELL, Cell, Cells, Spot};
use super::free::Layout;
use super::strips::strips;
use super::ways::Field;
use super::{SupplyArea, SupplyNet};

/// The middle of an area is so many times as wide as its current needs, and within these bounds.
const TIMES: Nm = 3;
const USUAL: std::ops::RangeInclusive<Nm> = 3 * MM / 2..=6 * MM;
/// No part of an area is narrower than this, in cells, but where a pad between others leaves less.
const THIN: i32 = 2;
/// Gaps up to this in an area are filled, in cells.
const GAP: i32 = 4;
/// So far from a pad its area may end where neighbours leave no room at it, in cells. A track does the rest.
const SHORT: i32 = 3;
/// Spokes end so far from their pad, past the gap round it, in cells.
const PAST_GAP: i32 = 2;
/// A pad without much current is joined if the way to it is no longer than this, in cells.
const REACH: usize = 8;
/// A way may be a quarter and so much longer than along the grid, in cells. A track gets there with less of the board.
const DETOUR: usize = 3;

/// So many pads are tried as the start of the ways. With more, a board where nothing can be joined would take long.
const STARTS: usize = 12;

/// An area on its way.
pub(super) struct Plan<'a> {
    of: &'a SupplyNet,
    free: Cells,
    /// What each cell costs besides, as others need it.
    dear: &'a [u32],
    /// Between the pins of others, and at small parts of its own, whose spokes let less through.
    under_parts: Cells,
    /// Where the ground at small parts needs room for its spokes.
    grounds: Cells,
    /// Those with much current, what feeds them first, and all others.
    carrying: Vec<Spot>,
    others: Vec<Spot>,
    /// All of them, with the part each is of.
    parts: Vec<(u32, Spot)>,
    /// Those of small parts with two ends, which get spokes.
    small: Vec<((u32, u32), Spot)>,
    /// The parts that all the current goes through.
    in_series: Vec<u32>,
    /// In cells.
    least: i32,
    wanted: i32,
    ways: Vec<Vec<Cell>>,
    pub shape: Cells,
}

impl<'a> Plan<'a> {
    pub fn new(layout: &'a Layout, of: &'a SupplyNet, taken: &Cells) -> Self {
        let cells = |length: Nm| ((length + CELL - 1) / CELL) as i32;
        let least = layout.least_width(of);
        let wanted = (TIMES * least).clamp(*USUAL.start(), *USUAL.end());
        let of_net = layout.pads_of(of.net);
        let small = of_net.iter().filter(|&&pad| layout.is_small(pad));
        let small: Vec<_> = small.filter_map(|&pad| Some((pad, layout.pad(pad)?))).collect();
        let in_series = small.iter().filter(|(pad, _)| layout.is_in_series(*pad));
        let in_series = in_series.map(|(pad, _)| pad.0).collect();
        let mut under_parts = layout.under_others(of.net);
        small.iter().for_each(|(_, pad)| under_parts.put(pad.grown(1)));
        let parts = of_net
            .iter()
            .filter_map(|&pad| Some((pad.0, layout.pad(pad)?)))
            .collect();
        let rest = of_net.into_iter().filter(|pad| !of.carrying.contains(pad));
        let mut plan = Self {
            of,
            free: layout.free_for(of.net),
            grounds: layout.grounds(of.net),
            dear: layout.dear(),
            under_parts,
            parts,
            small,
            in_series,
            carrying: of.carrying.iter().filter_map(|&pad| layout.pad(pad)).collect(),
            others: rest.filter_map(|pad| layout.pad(pad)).collect(),
            least: cells(least).max(THIN),
            wanted: cells(wanted),
            ways: Vec::new(),
            shape: Cells::none(layout.sheet()),
        };
        plan.seed(taken);
        plan
    }

    /// Where an area of the least width fits, and what a way there goes by.
    fn roomy(&self, taken: &Cells) -> Cells {
        self.free.without(taken).opened(self.least)
    }

    fn field<'b>(&'b self, roomy: &'b Cells, deep: &'b [i32]) -> Field<'b> {
        Field {
            free: roomy,
            deep,
            dear: self.dear,
            under_parts: &self.under_parts,
            wanted: (self.wanted + 1) / 2,
        }
    }

    /// The ways between the pads with much current, as wide as they have to be. From what feeds the net if it can be
    /// joined to anything, or else from the next. If none can, one pad is in, for what lies beside it.
    fn seed(&mut self, taken: &Cells) {
        let roomy = self.roomy(taken);
        let trees = (0..self.carrying.len().min(STARTS)).map(|first| self.tree(first, &roomy));
        let joins_parts = |ways: &Vec<Vec<Cell>>| self.parts_on(&strips(ways, &roomy, self.least)) > 1;
        self.ways = trees.into_iter().find(joins_parts).unwrap_or_default();
        self.shape = match self.ways.is_empty() {
            true => self.busiest(&roomy).unwrap_or(Cells::none(roomy.sheet)),
            false => strips(&self.ways, &roomy, self.least),
        };
    }

    /// The pad with much current that has most other parts beside it, what feeds the net first.
    fn busiest(&self, roomy: &Cells) -> Option<Cells> {
        let reached = |pad: &Spot| {
            let mut cells = Cells::none(roomy.sheet);
            cells.put(pad.grown(REACH as i32));
            Reverse(self.parts_on(&cells))
        };
        let pads = self.carrying.iter().filter(|pad| landing(pad, roomy).is_some());
        landing(pads.min_by_key(|pad| reached(pad))?, roomy)
    }

    /// The ways from one pad to all others that can be joined to it.
    fn tree(&self, first: usize, roomy: &Cells) -> Vec<Vec<Cell>> {
        let deep = roomy.depths();
        let mut ways = Vec::new();
        let Some(mut seed) = landing(&self.carrying[first], roomy) else {
            return ways;
        };
        let landings = self.carrying.iter().filter_map(|pad| landing(pad, roomy));
        let mut left: Vec<Vec<Cell>> = landings.map(|cells| cells.all().collect()).collect();
        left.retain(|pad| !pad.iter().any(|cell| seed.has(*cell)));
        // The nearest one first, from all there is by then.
        while !left.is_empty() {
            let mut goals = Cells::none(roomy.sheet);
            goals.put(left.iter().flatten().copied());
            let Some(way) = self.field(roomy, &deep).way(&seed, &goals, usize::MAX) else {
                break;
            };
            let there = way[0];
            if way.len() <= 5 * straight(&way) / 4 + DETOUR {
                seed.put(way.iter().copied());
                ways.push(way);
            }
            left.retain(|pad| !pad.contains(&there));
        }
        ways
    }

    /// The area round the ways: as wide as it is wanted, over the pads beside it, and straightened.
    pub fn spread(&mut self, taken: &Cells) {
        // The ways and the pads of the net come before the room at others.
        let mut first = self.shape.clone();
        first.put(self.pads().flat_map(|pad| pad.grown(0)));
        let free = self.free.without(taken);
        let free = free.without(&self.grounds).or(&free.and(&first));
        let roomy = free.opened(self.least);
        let mut shape = self.shape.or(&strips(&self.ways, &roomy, self.wanted));
        for pad in &self.carrying {
            if pad.is_near(&self.shape, SHORT) {
                shape.put(round(pad, &free));
            }
        }
        shape = self.straight(&shape, &free);
        self.take_in_others(&mut shape, &roomy, &free);
        let shape = self.straight(&shape, &free);
        let on_pads: Vec<Cell> = self
            .pads()
            .flat_map(|pad| pad.grown(0))
            .filter(|cell| shape.has(*cell))
            .collect();
        let may_be = |cut: &Cells| {
            on_pads.iter().all(|cell| cut.has(*cell)) && self.straight(cut, &Cells::none(free.sheet)) == *cut
        };
        self.shape = shape.with_few_corners(&free, may_be);
    }

    /// The pads without much current that lie beside an area.
    fn take_in_others(&self, shape: &mut Cells, roomy: &Cells, free: &Cells) {
        let deep = roomy.depths();
        for pad in &self.others {
            let Some(goal) = landing(pad, roomy) else { continue };
            if let Some(way) = self.field(roomy, &deep).way(shape, &goal, REACH) {
                let strip = strips(&[way], roomy, self.least.max(self.wanted / 2));
                *shape = shape.or(&strip);
                shape.put(round(pad, free));
            }
        }
    }

    /// Without gaps and without what is too narrow, and only the piece that has most of the pads.
    fn straight(&self, shape: &Cells, free: &Cells) -> Cells {
        let shape = shape.closed(GAP, free);
        let mut left = shape.opened(self.least);
        // A pad between close neighbours has less room beside it than an area takes elsewhere.
        left.put(self.pads().flat_map(|pad| pad.grown(0)).filter(|cell| shape.has(*cell)));
        let mut best = (0, Cells::none(free.sheet));
        loop {
            let Some(cell) = left.all().next() else {
                break;
            };
            let piece = left.joined_to([cell]);
            let pads = self.pads_on(&piece);
            if pads > best.0 {
                best = (pads, piece.clone());
            }
            left = left.without(&piece);
        }
        best.1
    }

    fn pads_on(&self, piece: &Cells) -> usize {
        self.pads().filter(|pad| pad.is_near(piece, SHORT)).count()
    }

    fn pads(&self) -> impl Iterator<Item = &Spot> {
        self.carrying.iter().chain(&self.others)
    }

    fn parts_on(&self, piece: &Cells) -> usize {
        let parts = self.parts.iter().filter(|(_, pad)| pad.is_near(piece, SHORT));
        parts.map(|(part, _)| part).collect::<BTreeSet<_>>().len()
    }

    /// Nothing where what is wide enough for the current doesn't join two parts.
    pub fn area(&self, layer: LayerId) -> Option<SupplyArea> {
        (self.parts_on(&self.shape.opened(self.least)) > 1).then(|| SupplyArea {
            net: self.of.net,
            layer,
            outline: vec![self.shape.outline()],
            solid: self.without_spokes(),
        })
    }

    /// The small pads that spokes don't suit: the current goes through them or their part, or the area ends beside them.
    /// There the gap round the pad would cut through its edge and leave hooks of copper.
    fn without_spokes(&self) -> Vec<(u32, u32)> {
        let is_split = |pad: &Spot| {
            let mut rest = self.shape.clone();
            pad.grown(1).for_each(|cell| rest.set(cell, false));
            let rest = rest.opened(self.least);
            let mut there = self.pads().filter(|other| *other != pad && other.is_near(&rest, SHORT));
            let first = there.next().map(|first| rest.joined_to(first.grown(SHORT)));
            first.is_some_and(|piece| there.any(|other| !other.is_near(&piece, SHORT)))
        };
        let on_it = self.small.iter().filter(|(_, pad)| pad.is_near(&self.shape, 0));
        let solid = on_it.filter(|((part, _), pad)| {
            self.in_series.contains(part) || pad.sides_on(&self.shape, PAST_GAP) < 4 || is_split(pad)
        });
        solid.map(|(pad, _)| *pad).collect()
    }
}

/// Where an area meets a pad: on it, or as near as its neighbours leave room.
fn landing(pad: &Spot, roomy: &Cells) -> Option<Cells> {
    let by = (0..=SHORT).find(|by| pad.is_near(roomy, *by))?;
    let mut cells = Cells::none(roomy.sheet);
    cells.put(pad.grown(by).filter(|cell| roomy.has(*cell)));
    Some(cells)
}

/// A pad with the cells beside it that are free.
fn round(pad: &Spot, free: &Cells) -> impl Iterator<Item = Cell> {
    pad.grown(1).filter(|cell| free.has(*cell))
}

/// The cells between the ends of a way, along the grid.
fn straight(way: &[Cell]) -> usize {
    let (a, b) = (way[0], way[way.len() - 1]);
    (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as usize
}

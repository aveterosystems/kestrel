//! Which pads a copper area joins once it is filled, so that whoever drew it by its corners sees whether they were
//! right.

use std::{collections::HashSet, sync::Arc};

use ecad_connect::{Connectivity, ItemId};
use ecad_model::{Board, Nm, Point, Rect, Zone};
use ecad_rules::shape::pad_centre;

use crate::{
    names::net_name,
    words::{counted, listed, mm, trimmed},
};

/// How many of the pads it joins are named.
const NAMED: usize = 16;
/// How many of those it doesn't, the nearest ones. The rest are seldom meant to be.
const NEAREST: usize = 6;

/// What became of an area. See the [module](self).
pub(crate) struct Reached {
    net: String,
    /// Copper in square millimetres, on all its layers.
    copper: f64,
    pieces: usize,
    /// Names of the pads it joins.
    joined: Vec<String>,
    /// Those of its net on its layers that it doesn't, with their places, the nearest first.
    missed: Vec<String>,
}

impl Reached {
    /// The figures of an area of a board whose areas are filled.
    pub fn of(board: &Board, area: usize) -> Option<Self> {
        let zone = board.zones.get(area)?;
        let connections = Connectivity::new(board);
        let fills = (0..zone.fills.len()).map(|fill| ItemId::Fill { zone: area, fill });
        let its: Vec<ItemId> = fills.flat_map(|fill| connections.joined_to(fill)).collect();
        let (mut joined, mut missed): (Vec<Pad>, Vec<Pad>) = pads(board, zone).partition(|pad| its.contains(&pad.id));
        let extent = Rect::around(zone.outline.iter().flatten().copied());
        missed.sort_by_key(|pad| away(pad.at, extent));
        // A pin may have several pads.
        for pads in [&mut joined, &mut missed] {
            let mut named = HashSet::new();
            pads.retain(|pad| named.insert(pad.name.clone()));
        }
        let places = missed
            .iter()
            .map(|pad| format!("{} at x {}, y {}", pad.name, mm(pad.at.x), mm(pad.at.y)));
        Some(Self {
            net: net_name(board, zone.net),
            copper: zone.fills.iter().map(|fill| size(&fill.outline)).sum(),
            pieces: zone.fills.len(),
            missed: places.collect(),
            joined: joined.into_iter().map(|pad| pad.name).collect(),
        })
    }

    pub fn has_copper(&self) -> bool {
        self.pieces > 0
    }

    /// Such as "It has 62 mm² of copper and joins Q1.1, D1.1. Not joined by it: C1.1 at x 130.2 mm, y 69.1 mm."
    pub fn in_words(&self) -> String {
        let mut said = match (self.pieces, self.joined.is_empty()) {
            (0, _) => "It has no copper.".to_owned(),
            (_, true) => format!("It has {} and joins no pad of {}.", self.copper(), self.net),
            (_, false) => format!("It has {} and joins {}.", self.copper(), listed(&self.joined, NAMED)),
        };
        if !self.missed.is_empty() {
            said += &format!(" Not joined by it: {}.", listed(&self.missed, NEAREST));
        }
        said
    }

    /// "62 mm² of copper", and in how many pieces if there are several.
    fn copper(&self) -> String {
        let copper = format!("{} mm² of copper", trimmed(self.copper, 0));
        match self.pieces {
            1 => copper,
            pieces => format!("{copper} in {}", counted(pieces, "piece")),
        }
    }
}

struct Pad {
    id: ItemId,
    name: String,
    at: Point,
}

/// The pads of the net of an area that have copper on its layers.
fn pads<'a>(board: &'a Board, zone: &'a Arc<Zone>) -> impl Iterator<Item = Pad> + 'a {
    let parts = board.footprints.iter().enumerate();
    parts.flat_map(move |(footprint, part)| {
        let its = part.pads.iter().enumerate();
        let its = its.filter(|(_, pad)| pad.net == zone.net && zone.layers.iter().any(|on| pad.layers.contains(on)));
        its.map(move |(pad, own)| Pad {
            id: ItemId::Pad { footprint, pad },
            name: format!("{}.{}", part.reference(), own.number),
            at: pad_centre(own, &part.place),
        })
    })
}

/// How far a place is from a box, along the axis where it is further.
fn away(at: Point, from: Rect) -> Nm {
    let past = |at: Nm, low: Nm, high: Nm| (low - at).max(at - high).max(0);
    past(at.x, from.min.x, from.max.x).max(past(at.y, from.min.y, from.max.y))
}

/// What a closed line has in it, in square millimetres.
fn size(ring: &[Point]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let twice: f64 = ring
        .iter()
        .zip(next)
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum();
    twice.abs() / 2e12
}

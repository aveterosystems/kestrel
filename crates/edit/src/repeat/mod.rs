//! Repeating a layout: parts that are laid out, with their tracks and what else belongs to them, and the other parts
//! of the board, or of another one, that are joined in the same way and can be laid out like them.
//!
//! - this file: a laid-out block, and the sets of parts it can be repeated for
//! - `matching`: finding those sets
//!
//! What repeating does to a board is [`Command::RepeatLayout`](crate::Command::RepeatLayout).

mod matching;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

use crate::Item;
use crate::bounds::{around, body};

/// Parts that are laid out, and what goes with them. It stays as it was, whatever happens to the board.
#[derive(Clone, Debug)]
pub struct Block {
    /// The board it is on, which costs nothing to keep.
    pub(crate) from: Board,
    /// The main part first, by which the copies are placed.
    pub(crate) parts: Vec<u32>,
    pub(crate) others: Vec<Item>,
}

/// Parts that a block can be repeated for, in the order the block has its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Twin {
    pub parts: Vec<u32>,
}

impl Block {
    /// The parts, tracks, vias, areas and drawings among some items. Areas that forbid nothing are the rooms KiCad
    /// places the parts of a sheet in, and the twins have their own. The main part is the one with the most pads.
    /// `None` without parts.
    pub fn new(board: &Board, items: &[Item]) -> Option<Self> {
        let part = |item: &Item| match item {
            Item::Footprint(n) => Some(*n),
            _ => None,
        };
        let mut parts: Vec<u32> = items.iter().filter_map(part).collect();
        parts.sort_unstable();
        parts.dedup();
        let size = |n: u32| {
            let r = body(board, Item::Footprint(n));
            (r.max.x - r.min.x) as i128 * (r.max.y - r.min.y) as i128
        };
        let main = parts
            .iter()
            .max_by_key(|&&n| (board.footprints[n as usize].pads.len(), size(n), std::cmp::Reverse(n)))
            .copied()?;
        let is_room = |n: u32| board.zones[n as usize].keepout == Some(Keepout::default());
        let is_other = |item: &&Item| match **item {
            Item::Footprint(_) | Item::Property(..) => false,
            Item::Zone(n) => !is_room(n),
            _ => true,
        };
        let block = Self {
            from: board.clone(),
            parts,
            others: items.iter().filter(is_other).copied().collect(),
        };
        Some(block.about(main))
    }

    /// The same with another main part, by which the copies are placed then.
    pub fn about(mut self, main: u32) -> Self {
        if let Some(at) = self.parts.iter().position(|&part| part == main) {
            self.parts[..=at].rotate_right(1);
        }
        self
    }

    pub fn main(&self) -> u32 {
        self.parts[0]
    }

    pub fn parts(&self) -> &[u32] {
        &self.parts
    }

    /// What is copied besides the parts.
    pub fn others(&self) -> &[Item] {
        &self.others
    }

    /// The other sets of the same parts, joined in the same way. When there are none, the part that nothing on the
    /// board stands for, as far as that can be told.
    pub fn twins(&self) -> Result<Vec<Twin>, Option<u32>> {
        matching::twins(&self.from, &self.parts, None)
    }

    /// The same on a board that may be another one than the block is on.
    pub fn twins_on(&self, board: &Board) -> Result<Vec<Twin>, Option<u32>> {
        let other = (!self.is_on(board)).then_some(board);
        matching::twins(&self.from, &self.parts, other)
    }

    /// The board it is on.
    pub fn board(&self) -> &Board {
        &self.from
    }

    /// Whether the block is on this board, as it is now or was before. The layers of a loaded board are never written
    /// to, so sharing them means the same file.
    pub fn is_on(&self, board: &Board) -> bool {
        Arc::ptr_eq(&self.from.layers, &board.layers)
    }

    fn has_copper(&self) -> bool {
        self.others
            .iter()
            .any(|item| matches!(item, Item::Track(_) | Item::Via(_)))
    }

    /// The tracks, vias and areas that join a twin on a board now, which those of the block come in place of. `box_`
    /// is where the block will be.
    pub(crate) fn copper_of(&self, board: &Board, twin: &Twin, there: Rect) -> Vec<Item> {
        if !self.has_copper() {
            return vec![];
        }
        let nets = Nets::of(board, twin);
        let here = around(twin.parts.iter().map(|&n| body(board, Item::Footprint(n))));
        let within = |item: Item| {
            let r = body(board, item);
            [here, there].iter().any(|area| r.union(*area) == *area)
        };
        // Copper of the block itself stays, wherever the copies go.
        let own = self.others.iter().filter(|_| self.is_on(board));
        let own: HashSet<u32> = own.filter_map(|item| item.src(&self.from)).collect();
        let goes = |item: Item, net: NetId, src: Source| {
            let is_own = src.is_some_and(|n| own.contains(&n));
            !is_own && (nets.inner.contains(&net) || nets.shared.contains(&net) && within(item))
        };
        let tracks = (0..).zip(&*board.tracks).map(|(n, t)| (Item::Track(n), t.net, t.src));
        let vias = (0..).zip(&*board.vias).map(|(n, v)| (Item::Via(n), v.net, v.src));
        let has_zones = self.others.iter().any(|item| matches!(item, Item::Zone(_)));
        let zones = (0..)
            .zip(&*board.zones)
            .filter(|(_, z)| has_zones && z.keepout.is_none());
        let zones = zones.map(|(n, z)| (Item::Zone(n), z.net, z.src));
        let all = tracks.chain(vias).chain(zones);
        all.filter(|&(item, net, src)| goes(item, net, src))
            .map(|(item, ..)| item)
            .collect()
    }

    /// Whether a twin on a board has tracks already, which would go.
    pub fn is_routed(&self, board: &Board, twin: &Twin) -> bool {
        !self.copper_of(board, twin, Rect::EMPTY).is_empty()
    }

    /// The nets of a twin by those of the block, from the pads that stand for each other.
    pub(crate) fn nets_of(&self, board: &Board, twin: &Twin) -> HashMap<NetId, NetId> {
        let mut nets = HashMap::new();
        for (&own, &other) in self.parts.iter().zip(&twin.parts) {
            let other = matching::pins(&board.footprints[other as usize]);
            for (pad, net) in matching::pins(&self.from.footprints[own as usize]) {
                if net != NetId::NONE {
                    nets.entry(net)
                        .or_insert(other.get(pad).copied().unwrap_or(NetId::NONE));
                }
            }
        }
        nets
    }
}

/// The nets on the pads of a twin.
struct Nets {
    /// Those that join nothing else.
    inner: HashSet<NetId>,
    shared: HashSet<NetId>,
}

impl Nets {
    fn of(board: &Board, twin: &Twin) -> Self {
        let own: HashSet<u32> = twin.parts.iter().copied().collect();
        let on = |is_own: bool| {
            let parts = (0..).zip(&*board.footprints);
            let parts = parts.filter(move |(n, _)| own.contains(n) == is_own);
            parts.flat_map(|(_, part)| part.pads.iter().map(|pad| pad.net))
        };
        let mut inner: HashSet<NetId> = on.clone()(true).collect();
        inner.remove(&NetId::NONE);
        let elsewhere: HashSet<NetId> = on(false).collect();
        let shared = inner.intersection(&elsewhere).copied().collect();
        inner.retain(|net| !elsewhere.contains(net));
        Self { inner, shared }
    }
}

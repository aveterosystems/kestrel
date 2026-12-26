//! What lies on the way between two pads of a net, for `A.fromTo('U1-*', 'U2-*')`.
//!
//! Ported from KiCad's `pcbnew/connectivity/from_to_cache.cpp`.
//! Copyright (C) CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, OnceLock, RwLock};

use ecad_model::{Board, Footprint, LayerSet, NetId, Pad, Point, TrackShape};

use crate::expression::matches_wildcard;
use crate::shape::{self, Outline};
use crate::{Item, ItemId};

/// The addresses of all items on the ways between pads.
type Way = Arc<HashSet<usize>>;

#[derive(Default)]
pub(super) struct Paths {
    /// The ways that have been asked for, by net and by the two names.
    known: RwLock<HashMap<(NetId, String), Way>>,
    /// Tracks, vias and pads.
    by_net: OnceLock<HashMap<NetId, Vec<ItemId>>>,
}

impl Paths {
    pub fn have(&self, item: Item, from: &str, to: &str, board: &Board) -> bool {
        let Some(net) = item.net(board).filter(|&n| n != NetId::NONE) else {
            return false;
        };
        let key = (net, format!("{from}\n{to}"));
        let known = self.known.read().ok().and_then(|paths| paths.get(&key).cloned());
        let path = known.unwrap_or_else(|| {
            let found = Arc::new(find(board, self.on_net(net, board), from, to));
            if let Ok(mut paths) = self.known.write() {
                paths.insert(key, found.clone());
            }
            found
        });
        path.contains(&address(item))
    }

    fn on_net(&self, net: NetId, board: &Board) -> &[ItemId] {
        let by_net = self.by_net.get_or_init(|| {
            let mut by_net: HashMap<NetId, Vec<ItemId>> = HashMap::new();
            for id in ItemId::all(board) {
                if let Some(item @ (Item::Track(_) | Item::Via(_) | Item::Pad(..))) = id.find(board) {
                    by_net.entry(item.net(board).unwrap_or_default()).or_default().push(id);
                }
            }
            by_net
        });
        by_net.get(&net).map_or(&[], |ids| ids)
    }
}

fn address(item: Item) -> usize {
    fn of<T>(of: &T) -> usize {
        std::ptr::from_ref(of) as usize
    }
    match item.whole() {
        Item::Track(t) => of(t),
        Item::Via(v) => of(v),
        Item::Pad(_, p) => of(p),
        _ => 0,
    }
}

/// Something that carries the net, with the places where others may join it.
struct Piece<'a> {
    item: Item<'a>,
    layers: LayerSet,
    ends: Vec<Point>,
    outline: Outline,
}

impl<'a> Piece<'a> {
    fn new(item: Item<'a>, board: &Board) -> Option<Self> {
        let layers = item.layers(board);
        let first = layers.iter().next()?;
        let (ends, outline) = match item {
            Item::Track(t) => {
                let ends = match t.shape {
                    TrackShape::Line { start, end } => vec![start, end],
                    TrackShape::Arc(arc) => vec![arc.start, arc.end],
                };
                (ends, shape::track(t))
            }
            Item::Via(v) => (vec![v.at], shape::via(v, first)),
            Item::Pad(f, p) => (
                vec![f.place.apply(p.at)],
                Outline::new(shape::pad(&p.on(first), &f.place, 0)),
            ),
            _ => return None,
        };
        Some(Self {
            item,
            layers,
            ends,
            outline,
        })
    }

    fn joins(&self, other: &Self) -> bool {
        let reaches = |a: &Self, b: &Self| a.ends.iter().any(|&end| b.outline.contains(end));
        self.layers.0 & other.layers.0 != 0
            && self.outline.bounds.intersects(&other.outline.bounds)
            && (reaches(self, other) || reaches(other, self))
    }

    fn times_meant(&self, written: &str) -> usize {
        match self.item {
            Item::Pad(f, p) => times_meant(f, p, written),
            _ => 0,
        }
    }
}

/// Whether a rule means this pad, by `U1-3` or by `U1`, and how often.
fn times_meant(f: &Footprint, p: &Pad, written: &str) -> usize {
    // Most pads differ in the first letters already, and to write out the names of them all takes long.
    let letters = written.bytes().take_while(|letter| !b"*?".contains(letter));
    let pairs = letters.zip(f.reference().bytes());
    let mut plain = pairs.take_while(|(a, b)| a.is_ascii() && b.is_ascii());
    if plain.any(|(a, b)| !a.eq_ignore_ascii_case(&b)) {
        return 0;
    }
    let written = written.to_lowercase();
    let names = [format!("{}-{}", f.reference(), p.number), f.reference().to_owned()];
    names
        .iter()
        .filter(|name| matches_wildcard(&written, &name.to_lowercase()))
        .count()
}

/// Whether a rule about a way from or to `written` means this pad.
pub(crate) fn is_pad_meant(f: &Footprint, p: &Pad, written: &str) -> bool {
    times_meant(f, p, written) > 0
}

fn find(board: &Board, ids: &[ItemId], from: &str, to: &str) -> HashSet<usize> {
    let copper: LayerSet = board.copper().collect();
    let items = ids.iter().filter_map(|id| id.find(board));
    let on_copper = items.filter(|item| item.layers(board).0 & copper.0 != 0);
    let pieces: Vec<Piece> = on_copper.filter_map(|item| Piece::new(item, board)).collect();
    let starts = (0..pieces.len()).filter(|&n| pieces[n].times_meant(from) > 0);
    starts.flat_map(|start| path(&pieces, start, to)).collect()
}

/// The shortest way from a pad to the only one that `to` means, if there is just one.
fn path(pieces: &[Piece], start: usize, to: &str) -> Vec<usize> {
    let mut before: Vec<Option<usize>> = vec![None; pieces.len()];
    before[start] = Some(start);
    let mut queue = VecDeque::from([start]);
    let mut ends = Vec::new();
    while let Some(at) = queue.pop_front() {
        if at != start {
            let times = pieces[at].times_meant(to);
            ends.extend(std::iter::repeat_n(at, times));
        }
        for next in 0..pieces.len() {
            if before[next].is_none() && pieces[at].joins(&pieces[next]) {
                before[next] = Some(at);
                queue.push_back(next);
            }
        }
    }
    let &[end] = &ends[..] else {
        return Vec::new();
    };
    let back = std::iter::successors(Some(end), |&at| before[at].filter(|&b| b != at));
    back.map(|n| address(pieces[n].item)).collect()
}

//! What lies on the way between two pads of a net, for `A.fromTo('U1-*', 'U2-*')`.
//!
//! Ported from KiCad's `pcbnew/connectivity/from_to_cache.cpp`.
//! Copyright (C) CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, RwLock};

use ecad_model::{Board, LayerSet, NetId, Point, TrackShape};

use crate::Item;
use crate::expression::matches_wildcard;
use crate::shape::{self, Outline};

/// The addresses of all items on the ways between pads.
type Way = Arc<HashSet<usize>>;

/// The ways that have been asked for, by net and by the two names.
#[derive(Default)]
pub(super) struct Paths(RwLock<HashMap<(NetId, String), Way>>);

impl Paths {
    pub fn have(&self, item: Item, from: &str, to: &str, board: &Board) -> bool {
        let Some(net) = item.net(board).filter(|&n| n != NetId::NONE) else {
            return false;
        };
        let key = (net, format!("{from}\n{to}"));
        let known = self.0.read().ok().and_then(|paths| paths.get(&key).cloned());
        let path = known.unwrap_or_else(|| {
            let found = Arc::new(find(board, net, from, to));
            if let Ok(mut paths) = self.0.write() {
                paths.insert(key, found.clone());
            }
            found
        });
        path.contains(&address(item))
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
            Item::Pad(f, p) => (vec![f.place.apply(p.at)], Outline::new(shape::pad(p, &f.place, 0))),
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

    /// Whether a rule means this pad, by `U1-3` or by `U1`, and how often.
    fn times_meant(&self, written: &str) -> usize {
        let Item::Pad(f, p) = self.item else { return 0 };
        let written = written.to_lowercase();
        let names = [format!("{}-{}", f.reference(), p.number), f.reference().to_owned()];
        names
            .iter()
            .filter(|name| matches_wildcard(&written, &name.to_lowercase()))
            .count()
    }
}

fn find(board: &Board, net: NetId, from: &str, to: &str) -> HashSet<usize> {
    let pads = board
        .footprints
        .iter()
        .flat_map(|f| f.pads.iter().map(move |p| Item::Pad(f, p)));
    let tracks = board
        .tracks
        .iter()
        .map(Item::Track)
        .chain(board.vias.iter().map(Item::Via));
    let copper: LayerSet = board.copper().collect::<LayerSet>();
    let on_net = |item: &Item| item.net(board) == Some(net) && item.layers(board).0 & copper.0 != 0;
    let pieces: Vec<Piece> = pads
        .chain(tracks)
        .filter(on_net)
        .filter_map(|i| Piece::new(i, board))
        .collect();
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

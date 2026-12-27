//! A board on its way from one state to another.

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;
use std::sync::Arc;

use ecad_edit::{Item, around, body, part_at};
use ecad_model::*;

use super::growing::{Growth, Piece, grow};
use super::{NETS, PARTS, Span, TRAVEL, beat, eased, glide, part_way};

/// How a board gets from one state to the next. Its items go by their numbers in the later one.
pub struct BoardPassage {
    after: Board,
    parts: Vec<Part>,
    tracks: Vec<(usize, Growth)>,
    vias: Vec<(usize, f64)>,
    /// Areas are filled anew after everything else, and look as before until then.
    zones: Vec<(usize, Option<Arc<Zone>>)>,
    /// When each net with new copper has all of it.
    nets: BTreeMap<NetId, f64>,
    seconds: f64,
}

/// A part that moves, or that is new and has no place it comes from.
struct Part {
    number: usize,
    from: Option<Placement>,
    span: Span,
}

impl BoardPassage {
    /// `None` when there is nothing to watch: no part moves or is new, and no copper is laid.
    pub fn new(before: &Board, after: &Board) -> Option<Self> {
        let (parts, placed) = parts(before, after);
        let (tracks, reached, grown) = tracks(before, after, placed);
        let (vias, drilled) = vias(before, after, &reached, placed);
        let seconds = grown
            .max(drilled)
            .max(parts.iter().map(|p| p.span.end()).fold(0., f64::max));
        if parts.is_empty() && tracks.is_empty() && vias.is_empty() {
            return None;
        }
        let mut nets = BTreeMap::new();
        let ends = tracks
            .iter()
            .map(|(n, growth)| (after.tracks[*n].net, growth.span.end()));
        for (net, end) in ends.chain(vias.iter().map(|(n, at)| (after.vias[*n].net, *at))) {
            let last = nets.entry(net).or_insert(end);
            *last = end.max(*last);
        }
        Some(Self {
            zones: zones(before, after),
            after: after.clone(),
            parts,
            tracks,
            vias,
            nets,
            seconds,
        })
    }

    /// How long it takes.
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    /// What a picture of the later state has to leave out on the way there.
    pub fn changed(&self) -> Vec<Item> {
        let parts = self.parts.iter().map(|part| Item::Footprint(part.number as u32));
        let tracks = self.tracks.iter().map(|(n, _)| Item::Track(*n as u32));
        let vias = self.vias.iter().map(|(n, _)| Item::Via(*n as u32));
        let zones = self.zones.iter().map(|(n, _)| Item::Zone(*n as u32));
        parts.chain(tracks).chain(vias).chain(zones).collect()
    }

    /// The box round everything that moves or is new, in both states.
    pub fn area(&self) -> Rect {
        let ends = around(self.changed().into_iter().map(|item| body(&self.after, item)));
        let (begun, items) = self.at(0.);
        ends.union(around(items.into_iter().map(|item| body(&begun, item))))
    }

    /// Whether all copper of a net is there after so many seconds, if it gets any.
    pub fn is_laid(&self, net: NetId, at: f64) -> bool {
        self.nets.get(&net).is_some_and(|end| *end <= at)
    }

    /// Whether parts move or are new, so that what joins them isn't where it was.
    pub fn moves_parts(&self) -> bool {
        !self.parts.is_empty()
    }

    /// The board after so many seconds, and which of what changes is there by then.
    pub fn at(&self, at: f64) -> (Board, Vec<Item>) {
        let mut board = self.after.clone();
        let mut there = vec![];
        for (n, zone) in &self.zones {
            if let Some(zone) = zone {
                Arc::make_mut(&mut board.zones)[*n] = zone.clone();
                there.push(Item::Zone(*n as u32));
            }
        }
        for part in self
            .parts
            .iter()
            .filter(|part| part.from.is_some() || at >= part.span.from)
        {
            there.push(Item::Footprint(part.number as u32));
            let (done, whole) = (part.span.done(at), &self.after.footprints[part.number]);
            if let Some(from) = part.from.filter(|_| done < 1.) {
                let place = glide(from, whole.place, eased(done));
                Arc::make_mut(&mut board.footprints)[part.number] = Arc::new(part_at(&self.after, whole, place));
            }
        }
        for (n, growth) in &self.tracks {
            let done = growth.span.done(at);
            if done > 0. {
                there.push(Item::Track(*n as u32));
            }
            if done > 0. && done < 1. {
                let track = &mut Arc::make_mut(&mut board.tracks)[*n];
                track.shape = grown(track.shape, done, growth.is_backwards);
            }
        }
        let drilled = self.vias.iter().filter(|(_, from)| at >= *from);
        there.extend(drilled.map(|(n, _)| Item::Via(*n as u32)));
        (board, there)
    }
}

/// The parts that move or are new, and when all are in place.
fn parts(before: &Board, after: &Board) -> (Vec<Part>, f64) {
    let old = &before.footprints;
    let by_uuid: HashMap<&str, usize> = old.iter().enumerate().map(|(n, f)| (&*f.uuid, n)).collect();
    let by_name: HashMap<&str, usize> = old.iter().enumerate().map(|(n, f)| (f.reference(), n)).collect();
    let was = |part: &Footprint| {
        let same = by_uuid.get(&*part.uuid).filter(|_| !part.uuid.is_empty());
        let named = || by_name.get(part.reference()).filter(|_| !part.reference().is_empty());
        same.or_else(named).map(|n| &old[*n])
    };
    let mut found: Vec<Part> = vec![];
    for (number, part) in after.footprints.iter().enumerate() {
        let was = was(part);
        if was.is_none_or(|was| was.place != part.place || was.side != part.side) {
            let from = was.map(|was| was.place);
            let span = Span { from: 0., takes: 0. };
            found.push(Part { number, from, span });
        }
    }
    // The large ones first, as someone puts them down.
    found.sort_by_key(|part| std::cmp::Reverse(after.footprints[part.number].pads.len()));
    let beat = beat(found.len(), PARTS);
    for (n, part) in found.iter_mut().enumerate() {
        let takes = if part.from.is_some() { TRAVEL } else { 0. };
        part.span = Span {
            from: n as f64 * beat,
            takes,
        };
    }
    // Copper sets out while the last parts settle.
    let last = found.last().map_or(0., |part| part.span.from + part.span.takes * 0.7);
    (found, last)
}

/// The tracks that are new, when each place on them is reached, and when all are there.
fn tracks(before: &Board, after: &Board, from: f64) -> (Vec<(usize, Growth)>, HashMap<Point, f64>, f64) {
    let key = |board: &Board, track: &Track| {
        let ends = match track.shape {
            TrackShape::Line { start, end } => (start.min(end), start.max(end), None),
            TrackShape::Arc(arc) => (arc.start.min(arc.end), arc.start.max(arc.end), Some(arc.mid)),
        };
        (ends, track.width, track.layer, net_name(board, track.net))
    };
    let old = before.tracks.iter().map(|track| key(before, track));
    let new = added(old, after.tracks.iter().map(|track| key(after, track)));
    let pieces: Vec<Piece<NetId>> = new.iter().map(|n| piece(&after.tracks[*n])).collect();
    let nets = pieces
        .iter()
        .map(|p| p.net)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let grown = grow(&pieces, from, beat(nets, NETS));
    (new.into_iter().zip(grown.pieces).collect(), grown.reached, grown.end)
}

fn piece(track: &Track) -> Piece<NetId> {
    let (ends, long) = match track.shape {
        TrackShape::Line { start, end } => ([start, end], start.distance(end)),
        TrackShape::Arc(arc) => ([arc.start, arc.end], arc.length()),
    };
    Piece {
        ends,
        long,
        net: track.net,
    }
}

/// The vias that are new with when they come, and when all are there: each once a track gets to it, and those that no
/// new track gets to one after the other.
fn vias(before: &Board, after: &Board, reached: &HashMap<Point, f64>, from: f64) -> (Vec<(usize, f64)>, f64) {
    let key = |board: &Board, via: &Via| (via.at, via.size, via.drill, via.span, net_name(board, via.net));
    let old = before.vias.iter().map(|via| key(before, via));
    let new = added(old, after.vias.iter().map(|via| key(after, via)));
    let alone = new
        .iter()
        .filter(|n| !reached.contains_key(&after.vias[**n].at))
        .count();
    let mut alone = (0..alone).map(|n| from + n as f64 * beat(alone, PARTS));
    let mut when = |n: usize| {
        let track = reached.get(&after.vias[n].at).copied();
        track.or_else(|| alone.next()).unwrap_or(from)
    };
    let vias: Vec<(usize, f64)> = new.into_iter().map(|n| (n, when(n))).collect();
    let last = vias.iter().map(|via| via.1).fold(0., f64::max);
    (vias, last)
}

/// The areas that look different, each with how it looked before if its layers are the same.
fn zones(before: &Board, after: &Board) -> Vec<(usize, Option<Arc<Zone>>)> {
    let has_uuids = after.zones.iter().chain(&*before.zones).all(|zone| zone.uuid != 0);
    let was = |n: usize, zone: &Zone| {
        let same = before
            .zones
            .iter()
            .find(|old| old.uuid == zone.uuid)
            .filter(|_| has_uuids);
        let same = same.or_else(|| before.zones.get(n));
        same.filter(|old| old.layers == zone.layers && net_name(before, old.net) == net_name(after, zone.net))
    };
    let mut found = vec![];
    for (n, zone) in after.zones.iter().enumerate() {
        let was = was(n, zone);
        if !was.is_some_and(|was| Arc::ptr_eq(was, zone) || was.fills == zone.fills && was.outline == zone.outline) {
            let as_it_was = |old: &Arc<Zone>| {
                let mut old = Zone::clone(old);
                old.net = zone.net;
                Arc::new(old)
            };
            found.push((n, was.map(as_it_was)));
        }
    }
    found
}

/// The places of the new things that aren't among the old ones. Of several alike, as many are new as there are more.
fn added<K: Hash + Eq>(old: impl Iterator<Item = K>, new: impl Iterator<Item = K>) -> Vec<usize> {
    let mut there: HashMap<K, usize> = HashMap::new();
    old.for_each(|key| *there.entry(key).or_default() += 1);
    let mut is_new = |key: &K| match there.get_mut(key) {
        Some(left) if *left > 0 => {
            *left -= 1;
            false
        }
        _ => true,
    };
    let new = new.enumerate().filter(|(_, key)| is_new(key));
    new.map(|(n, _)| n).collect()
}

fn net_name(board: &Board, net: NetId) -> Arc<str> {
    board
        .nets
        .get(net.0 as usize)
        .map(|net| net.name.clone())
        .unwrap_or_default()
}

/// The first part of a track, from either end.
fn grown(shape: TrackShape, done: f64, is_backwards: bool) -> TrackShape {
    match shape {
        TrackShape::Line { start, end } => {
            let (from, to) = if is_backwards { (end, start) } else { (start, end) };
            TrackShape::Line {
                start: from,
                end: part_way(from, to, done),
            }
        }
        TrackShape::Arc(arc) => TrackShape::Arc(grown_arc(arc, done, is_backwards)),
    }
}

fn grown_arc(arc: Arc3, done: f64, is_backwards: bool) -> Arc3 {
    let Some(sweep) = arc.sweep() else { return arc };
    let along = |share: f64| {
        let turned = sweep.from + sweep.by * if is_backwards { 1. - share } else { share };
        let from_middle = |middle: f64, by: f64| (middle + sweep.radius * by).round() as Nm;
        Point::new(from_middle(sweep.cx, turned.cos()), from_middle(sweep.cy, turned.sin()))
    };
    Arc3 {
        start: if is_backwards { arc.end } else { arc.start },
        mid: along(done / 2.),
        end: along(done),
    }
}

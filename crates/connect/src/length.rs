//! How long the copper of a net is, and the way from one pad to another.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashSet};

use ecad_model::*;

use crate::Connectivity;
use crate::item::{Item, ItemId, Slot};
use crate::solid::{Bow, meeting, nearest_on_line};

/// Track lengths along the middle of the copper, and the height of vias.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Length {
    pub tracks: Nm,
    /// Only between the layers that are used, not the whole hole.
    pub vias: Nm,
    pub via_count: usize,
}

impl Length {
    pub fn total(&self) -> Nm {
        self.tracks + self.vias
    }
}

/// Somewhere on the way: an item, and where the way enters it.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Step {
    total: Nm,
    length: Length,
    slot: Slot,
    from: Option<Slot>,
    at: Point,
    /// Unknown until the way first uses copper on one layer only.
    layer: Option<LayerId>,
}

impl Connectivity {
    /// All tracks and vias of a net together. Filled zones have no length.
    pub fn length_of(&self, net: NetId) -> Length {
        let members: BTreeSet<Slot> = self.members(net).collect();
        self.length_among(&members)
    }

    /// Some tracks and vias of a net together, as if there were no others. A track that ends in a pad
    /// is measured to its middle when that pad is among them.
    pub fn length_of_items(&self, items: impl IntoIterator<Item = ItemId>) -> Length {
        let members: BTreeSet<Slot> = items.into_iter().filter_map(|id| self.places.get(id)).collect();
        self.length_among(&members)
    }

    fn length_among(&self, members: &BTreeSet<Slot>) -> Length {
        let depths = copper_depths(&self.board);
        let mut length = Length::default();
        let mut tracks = 0.0;
        for &slot in members {
            match self.items[slot].id {
                ItemId::Track(i) => tracks += self.outside_pads(i, slot, members),
                ItemId::Via(_) => {
                    length.vias += self.via_height(slot, members, &depths);
                    length.via_count += 1;
                }
                _ => {}
            }
        }
        length.tracks = whole_number(tracks);
        length
    }

    /// How long a signal takes along the copper of a net, in attoseconds, measured as [`Self::length_of`] is.
    /// `track` gives the attoseconds for each nanometre of a track, and `via` those of a nanometre of via.
    pub fn delay_of(&self, net: NetId, track: impl Fn(&Track) -> f64, via: f64) -> f64 {
        let members: BTreeSet<Slot> = self.members(net).collect();
        let depths = copper_depths(&self.board);
        let each = members.iter().map(|&slot| match self.items[slot].id {
            ItemId::Track(i) => self.outside_pads(i, slot, &members) * track(&self.board.tracks[i]),
            ItemId::Via(_) => self.via_height(slot, &members, &depths) as f64 * via,
            _ => 0.0,
        });
        each.sum()
    }

    /// Between the layers that are used, not the whole hole.
    fn via_height(&self, slot: Slot, members: &BTreeSet<Slot>, depths: &[Nm]) -> Nm {
        let used = self
            .items
            .connected(slot)
            .filter(|(other, item)| only_layer(item).is_some() && (item.is_pad() || members.contains(other)));
        let depths: Vec<Nm> = used.filter_map(|(_, o)| depth(depths, o.first_layer()?)).collect();
        depths.iter().max().zip(depths.iter().min()).map_or(0, |(a, b)| a - b)
    }

    /// The shortest way between two items through tracks, vias and pads. `None` when there is none,
    /// or only one through a filled zone.
    pub fn length_between(&self, from: ItemId, to: ItemId) -> Option<Length> {
        let (start, goal) = (self.places.get(from)?, self.places.get(to)?);
        let cluster = |slot: Slot| (self.items[slot].carried, self.items[slot].cluster);
        if cluster(start) != cluster(goal) {
            return None;
        }
        let depths = copper_depths(&self.board);
        let mut seen = HashSet::new();
        let mut open = BinaryHeap::from([Reverse(Step {
            total: 0,
            length: Length::default(),
            slot: start,
            from: None,
            at: *self.items[start].anchors.first()?,
            layer: only_layer(&self.items[start]),
        })]);
        while let Some(Reverse(step)) = open.pop() {
            if step.slot == goal {
                return Some(step.length);
            }
            if !seen.insert((step.slot, step.from)) {
                continue;
            }
            for (next, item) in self.items.connected(step.slot) {
                if !item.is_fill() && Some(next) != step.from {
                    open.push(Reverse(self.onward(&step, next, &depths)));
                }
            }
        }
        None
    }

    /// Goes through an item to the next.
    fn onward(&self, step: &Step, next: Slot, depths: &[Nm]) -> Step {
        let (here, there) = (&self.items[step.slot], &self.items[next]);
        let (leave, enter) = self.joint(here, there);
        let layer = only_layer(here).or(only_layer(there)).or(step.layer);
        let mut length = step.length;
        match here.id {
            ItemId::Track(i) => {
                let came = step.from.map(|slot| &self.items[slot]);
                length.tracks += self.run(i, (step.at, came), (leave, Some(there)));
            }
            ItemId::Via(_) => {
                let depths = [step.layer, layer].map(|l| depth(depths, l?));
                length.vias += depths[0].zip(depths[1]).map_or(0, |(a, b)| (a - b).abs());
                length.via_count += 1;
            }
            _ => {}
        }
        // Between a pad and a track, the run along the track has this.
        let has_track = matches!(here.id, ItemId::Track(_)) || matches!(there.id, ItemId::Track(_));
        if !(has_track && (here.is_pad() || there.is_pad())) {
            length.tracks += whole_number(leave.distance(enter));
        }
        Step {
            total: length.total(),
            length,
            slot: next,
            from: Some(step.slot),
            at: enter,
            layer,
        }
    }

    /// How far it is along a track from one place to another, and on to the middle of a pad there.
    fn run(&self, track: usize, from: (Point, Option<&Item>), to: (Point, Option<&Item>)) -> Nm {
        let track = &self.board.tracks[track];
        let [near, far] = [from.0, to.0].map(|p| along(&track.shape, p));
        let pad = |item: Option<&'_ Item>, near, far| match item.filter(|item| item.is_pad()) {
            Some(pad) => way_out(pad, track, near, far),
            None => (near, 0.0),
        };
        let ((start, before), (end, after)) = (pad(from.1, near, far), pad(to.1, far, near));
        // Pads that overlap leave nothing in between.
        let between = if (end - start) * (far - near) > 0.0 {
            (end - start).abs()
        } else {
            0.0
        };
        whole_number(before + between + after)
    }

    /// The length of a track without what is under pads, and from there straight to their middles.
    fn outside_pads(&self, track: usize, slot: Slot, members: &BTreeSet<Slot>) -> f64 {
        let track = &self.board.tracks[track];
        let whole = whole(&track.shape);
        // How much longer the way is at each end for going to the middle of a pad there.
        let mut longer = [f64::INFINITY; 2];
        let pads = self.items.connected(slot).filter(|(_, other)| other.is_pad());
        for (_, pad) in pads.filter(|(pad, _)| members.contains(pad)) {
            let is_on = [0.0, whole].map(|end| is_on(pad, track, end));
            if is_on == [true; 2] {
                return 0.0;
            }
            for (end, (near, far)) in [(0.0, whole), (whole, 0.0)].into_iter().enumerate() {
                if is_on[end] {
                    let (out, to_middle) = way_out(pad, track, near, far);
                    longer[end] = longer[end].min(to_middle - (out - near).abs());
                }
            }
        }
        let longer: f64 = longer.into_iter().filter(|l| l.is_finite()).sum();
        (whole + longer).max(0.0)
    }

    /// Where two joined items meet: the place on each of them.
    fn joint(&self, a: &Item, b: &Item) -> (Point, Point) {
        let middle = |item: &Item| item.anchors.first().copied().unwrap_or_default();
        let line = |item: &Item| match item.id {
            ItemId::Track(i) => Some(flat(&self.board.tracks[i].shape)),
            _ => None,
        };
        match (line(a), line(b)) {
            (Some(a), Some(b)) => meeting(&a, &b),
            (Some(a), None) => (nearest_on_path(middle(b), &a), middle(b)),
            (None, Some(b)) => (middle(a), nearest_on_path(middle(a), &b)),
            (None, None) => (middle(a), middle(b)),
        }
    }
}

fn only_layer(item: &Item) -> Option<LayerId> {
    let mut layers = item.layers.iter();
    layers.next().filter(|_| layers.next().is_none())
}

fn flat(shape: &TrackShape) -> Vec<Point> {
    match shape {
        TrackShape::Line { start, end } => vec![*start, *end],
        TrackShape::Arc(arc) => arc.flatten(1000),
    }
}

/// Walks along a track from a place on a pad. Gives where it leaves the pad, and how far that is from
/// the pad's middle.
fn way_out(pad: &Item, track: &Track, near: f64, far: f64) -> (f64, f64) {
    let (mut on, mut off) = (near, far);
    if is_on(pad, track, far) {
        on = far;
    } else if is_on(pad, track, near) {
        while (off - on).abs() > 0.5 {
            let middle = (on + off) / 2.0;
            *(if is_on(pad, track, middle) { &mut on } else { &mut off }) = middle;
        }
    }
    let middle = pad.anchors.first().copied().unwrap_or_default();
    let edge = place(&track.shape, on);
    (along(&track.shape, edge), middle.distance(edge))
}

fn is_on(pad: &Item, track: &Track, along: f64) -> bool {
    pad.covers(place(&track.shape, along), 0.0, LayerSet::from_iter([track.layer]))
}

fn whole_number(length: f64) -> Nm {
    length.round() as Nm
}

fn whole(shape: &TrackShape) -> f64 {
    match shape {
        TrackShape::Line { start, end } => start.distance(*end),
        TrackShape::Arc(arc) => arc.length(),
    }
}

/// How far from the start of a track a place on it is.
fn along(shape: &TrackShape, p: Point) -> f64 {
    match shape {
        TrackShape::Line { start, .. } => start.distance(p),
        TrackShape::Arc(arc) => Bow::new(arc).map_or_else(|| arc.start.distance(p), |bow| bow.along(p)),
    }
}

/// The place on a track so far from its start.
fn place(shape: &TrackShape, along: f64) -> Point {
    let on_line = |start: Point, end: Point| {
        let share = along / start.distance(end).max(1.0);
        let step = |by: Nm| (by as f64 * share).round() as Nm;
        start + Point::new(step(end.x - start.x), step(end.y - start.y))
    };
    match shape {
        TrackShape::Line { start, end } => on_line(*start, *end),
        TrackShape::Arc(arc) => Bow::new(arc).map_or_else(|| on_line(arc.start, arc.end), |bow| bow.place(along)),
    }
}

fn nearest_on_path(p: Point, path: &[Point]) -> Point {
    let places = path.windows(2).map(|w| nearest_on_line(p, w[0], w[1]));
    places
        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
        .unwrap_or(p)
}

fn depth(depths: &[Nm], layer: LayerId) -> Option<Nm> {
    depths.get(layer.0 as usize).copied()
}

/// How deep in the board each copper layer is, by its place in the list of layers. The outer layers
/// count in full and the inner ones to their middle.
///
/// Ported from `BOARD_STACKUP::GetLayerDistance` in KiCad's
/// `pcbnew/board_stackup_manager/board_stackup.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
pub fn copper_depths(board: &Board) -> Vec<Nm> {
    let count = board.copper().count();
    // A board without a stack has its layers at equal distances.
    let gaps = count.max(2) as Nm - 1;
    let mut depths: Vec<Nm> = (0..count as Nm).map(|i| board.thickness * i / gaps).collect();
    let mut down = 0;
    for sheet in board.stackup.iter() {
        match sheet.kind {
            StackKind::Finish => continue,
            StackKind::Copper(layer) => {
                let share = match layer.0 as usize {
                    0 => 0,
                    last if last + 1 == count => sheet.thickness,
                    _ => sheet.thickness / 2,
                };
                if let Some(depth) = depths.get_mut(layer.0 as usize) {
                    *depth = down + share;
                }
            }
            StackKind::Core | StackKind::Prepreg => {}
        }
        down += sheet.thickness;
    }
    depths
}

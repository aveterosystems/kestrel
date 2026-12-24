//! How long the copper of a net is, and the way from one pad to another.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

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
        let depths = depths(&self.board);
        let mut length = Length::default();
        for slot in self.members(net) {
            match self.items[slot].id {
                ItemId::Track(i) => length.tracks += whole(&self.board.tracks[i].shape),
                ItemId::Via(_) => {
                    let used = self
                        .items
                        .connected(slot)
                        .filter(|(_, other)| other.layers.iter().count() == 1);
                    let depths: Vec<Nm> = used.filter_map(|(_, o)| depth(&depths, o.first_layer()?)).collect();
                    length.vias += depths.iter().max().zip(depths.iter().min()).map_or(0, |(a, b)| a - b);
                    length.via_count += 1;
                }
                _ => {}
            }
        }
        length
    }

    /// The shortest way between two items through tracks, vias and pads. `None` when there is none,
    /// or only one through a filled zone.
    pub fn length_between(&self, from: ItemId, to: ItemId) -> Option<Length> {
        let (start, goal) = (self.places.get(from)?, self.places.get(to)?);
        let cluster = |slot: Slot| (self.items[slot].carried, self.items[slot].cluster);
        if cluster(start) != cluster(goal) {
            return None;
        }
        let depths = depths(&self.board);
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
                let shape = &self.board.tracks[i].shape;
                length.tracks += (along(shape, leave) - along(shape, step.at)).abs();
            }
            ItemId::Via(_) => {
                let depths = [step.layer, layer].map(|l| depth(depths, l?));
                length.vias += depths[0].zip(depths[1]).map_or(0, |(a, b)| (a - b).abs());
                length.via_count += 1;
            }
            _ => {}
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

fn whole(shape: &TrackShape) -> Nm {
    let length = match shape {
        TrackShape::Line { start, end } => start.distance(*end),
        TrackShape::Arc(arc) => arc.length(),
    };
    length.round() as Nm
}

/// How far from the start of a track a place on it is.
fn along(shape: &TrackShape, p: Point) -> Nm {
    let length = match shape {
        TrackShape::Line { start, .. } => start.distance(p),
        TrackShape::Arc(arc) => Bow::new(arc).map_or_else(|| arc.start.distance(p), |bow| bow.along(p)),
    };
    length.round() as Nm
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
fn depths(board: &Board) -> Vec<Nm> {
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

//! What tracks, vias, pads and drawn copper of a net join, before any area is looked at.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, LayerSet, Machining, NetId, PadKind, Point, Rect};
use ecad_rules::Item;
use rayon::prelude::*;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use crate::areas::Areas;
use crate::items::{Entry, drawing_outline, pad_outline, place_of, track_outline, via_outline};
use crate::outline::{Ring, circle};
use crate::pour::Scene;
use crate::region::{Locator, turned_out};

/// Groups of things that touch.
#[derive(Clone, Default)]
pub(super) struct Groups {
    parents: Vec<usize>,
}

impl Groups {
    pub fn add(&mut self) -> usize {
        self.parents.push(self.parents.len());
        self.parents.len() - 1
    }

    pub fn of(&mut self, mut n: usize) -> usize {
        while self.parents[n] != n {
            self.parents[n] = self.parents[self.parents[n]];
            n = self.parents[n];
        }
        n
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.parents[a] = b;
    }
}

/// A track, via, pad or drawing of the net.
pub(super) struct Wire {
    pub rings: Vec<Ring>,
    pub bounds: Rect,
    /// Where it is copper, or gets its ring back from an area.
    pub layers: LayerSet,
    pub is_pad: bool,
    /// Whether it is what machining leaves of a ring: a wider hole, which tracks join but areas do not.
    pub is_milled: bool,
}

type Boxed = GeomWithData<Rectangle<[f64; 2]>, usize>;

/// The wires of one net.
#[derive(Default)]
pub(super) struct Wiring {
    pub wires: Vec<Wire>,
    pub groups: Groups,
    tree: RTree<Boxed>,
}

fn boxed(bounds: &Rect) -> AABB<[f64; 2]> {
    let corner = |p: Point| [p.x as f64, p.y as f64];
    AABB::from_corners(corner(bounds.min), corner(bounds.max))
}

impl Wiring {
    /// Each thing may be several wires, on different layers, which it joins.
    fn new(things: impl Iterator<Item = Vec<Wire>>) -> Self {
        let (mut wires, mut groups) = (Vec::new(), Groups::default());
        for thing in things {
            for (n, wire) in thing.into_iter().enumerate() {
                let group = groups.add();
                if n > 0 {
                    groups.join(group - 1, group);
                }
                wires.push(wire);
            }
        }
        let boxes = wires
            .iter()
            .enumerate()
            .map(|(n, w)| Boxed::new(Rectangle::from_aabb(boxed(&w.bounds)), n));
        let tree = RTree::bulk_load(boxes.collect());
        let mut wiring = Self { wires, groups, tree };
        for a in 0..wiring.wires.len() {
            let wire = &wiring.wires[a];
            let shape = Locator::new(&wire.rings);
            let near: Vec<usize> = wiring.near(&wire.bounds).filter(|&b| b > a).collect();
            for b in near {
                let other = &wiring.wires[b];
                let shares_layer = wire.layers.0 & other.layers.0 != 0;
                let joined = wiring.groups.of(a) == wiring.groups.of(b);
                if shares_layer && !joined && shape.meets(&other.rings) {
                    wiring.groups.join(a, b);
                }
            }
        }
        wiring
    }

    pub fn near(&self, bounds: &Rect) -> impl Iterator<Item = usize> {
        self.tree.locate_in_envelope_intersecting(boxed(bounds)).map(|b| b.data)
    }
}

/// The wiring of every net that has an area.
pub(super) fn wirings(scene: &Scene) -> HashMap<NetId, Wiring> {
    let board = scene.rules.board();
    let mut nets: HashMap<NetId, Vec<&Entry>> = HashMap::new();
    for area in scene.areas.list.iter().filter(|a| a.is_filled()) {
        nets.entry(area.zone.net).or_default();
    }
    // Things without a net are not joined to each other.
    nets.remove(&NetId::NONE);
    for entry in scene.nearby.all().iter().filter(|e| e.edge.is_none()) {
        let net = entry.item.net(board).and_then(|net| nets.get_mut(&net));
        if let Some(net) = net {
            net.push(entry);
        }
    }
    let copper: LayerSet = board.copper().collect();
    let wiring = |entries: Vec<&Entry>| Wiring::new(entries.into_iter().map(|e| wires(e, &scene.areas, board, copper)));
    nets.into_par_iter()
        .map(|(net, entries)| (net, wiring(entries)))
        .collect()
}

/// One for each shape it has, or none for what is no copper.
fn wires(entry: &Entry, areas: &Areas, board: &Board, copper: LayerSet) -> Vec<Wire> {
    let restored = |net, at, reach, own: LayerSet, holes: LayerSet| -> LayerSet {
        let back = |l: &LayerId| own.contains(*l) || areas.restores_ring(net, at, reach, *l);
        holes.iter().filter(back).collect()
    };
    let wire = |(layers, rings)| Wire {
        rings,
        bounds: entry.bounds,
        layers,
        is_pad: matches!(entry.item, Item::Pad(..)),
        is_milled: false,
    };
    let milled = |machining: &Option<Box<Machining>>, at: Point| -> Vec<Wire> {
        let width = |layer| Some((layer, board.milled(machining.as_deref(), layer)?));
        let holes = entry.layers.iter().filter_map(width);
        let holes = holes.map(|(layer, width)| Wire {
            is_milled: true,
            ..wire((
                [layer].into_iter().collect(),
                turned_out([circle(at, (width / 2) as f64, 0)]),
            ))
        });
        holes.collect()
    };
    let without = |layers: LayerSet, milled: &[Wire]| LayerSet(milled.iter().fold(layers.0, |l, w| l & !w.layers.0));
    match entry.item {
        Item::Track(track) => vec![wire((entry.layers, track_outline(track, 0)))],
        Item::Via(via) => {
            let reach = (via.drill / 2 + 1) as f64;
            let milled = milled(&via.machining, via.at);
            let on = without(restored(via.net, via.at, reach, via.pads, entry.layers), &milled);
            let rings = via.sizes().filter_map(|(layers, _)| {
                let layers = LayerSet(layers.0 & on.0);
                Some((layers, via_outline(via, layers.iter().next()?, 0)))
            });
            rings.map(wire).chain(milled).collect()
        }
        Item::Pad(footprint, pad) => {
            let own = LayerSet(pad.layers.0 & copper.0);
            let at = footprint.place.apply(pad.at);
            let layers = match pad.kind {
                PadKind::Through => restored(pad.net, at, 0.0, own, entry.layers),
                _ => own,
            };
            let milled = milled(&pad.machining, at);
            let looks = pad
                .looks(without(layers, &milled))
                .map(|(on, pad)| (on, pad_outline(footprint, &pad, 0)));
            looks.map(wire).chain(milled).collect()
        }
        Item::Shape(shape, footprint) => {
            let rings = drawing_outline(shape, &place_of(footprint), 0, false);
            vec![wire((entry.layers, rings))]
        }
        _ => Vec::new(),
    }
}

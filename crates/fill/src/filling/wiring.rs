//! What tracks, vias, pads and drawn copper of a net join, before any area is looked at.

use std::collections::HashMap;

use ecad_model::{LayerId, LayerSet, NetId, PadKind, Point, Rect};
use ecad_rules::Item;
use rayon::prelude::*;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use crate::areas::Areas;
use crate::items::{Entry, drawing_outline, pad_outline, place_of, track_outline, via_outline};
use crate::outline::Ring;
use crate::pour::Scene;
use crate::region::Locator;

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
    fn new(wires: Vec<Wire>) -> Self {
        let boxes = wires
            .iter()
            .enumerate()
            .map(|(n, w)| Boxed::new(Rectangle::from_aabb(boxed(&w.bounds)), n));
        let tree = RTree::bulk_load(boxes.collect());
        let mut wiring = Self {
            wires,
            groups: Groups::default(),
            tree,
        };
        wiring.wires.iter().for_each(|_| _ = wiring.groups.add());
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
    let wiring = |entries: Vec<&Entry>| {
        let wires = entries.into_iter().filter_map(|e| wire(e, &scene.areas, copper));
        Wiring::new(wires.collect())
    };
    nets.into_par_iter()
        .map(|(net, entries)| (net, wiring(entries)))
        .collect()
}

fn wire(entry: &Entry, areas: &Areas, copper: LayerSet) -> Option<Wire> {
    let restored = |net, at, reach, own: LayerSet, holes: LayerSet| -> LayerSet {
        let back = |l: &LayerId| own.contains(*l) || areas.restores_ring(net, at, reach, *l);
        holes.iter().filter(back).collect()
    };
    let (rings, layers) = match entry.item {
        Item::Track(track) => (track_outline(track, 0), entry.layers),
        Item::Via(via) => {
            let reach = (via.drill / 2 + 1) as f64;
            let layers = restored(via.net, via.at, reach, via.pads, entry.layers);
            (via_outline(via, 0), layers)
        }
        Item::Pad(footprint, pad) => {
            let own = LayerSet(pad.layers.0 & copper.0);
            let layers = match pad.kind {
                PadKind::Through => restored(pad.net, footprint.place.apply(pad.at), 0.0, own, entry.layers),
                _ => own,
            };
            (pad_outline(footprint, pad, 0), layers)
        }
        Item::Shape(shape, footprint) => (drawing_outline(shape, &place_of(footprint), 0, false), entry.layers),
        _ => return None,
    };
    Some(Wire {
        rings,
        bounds: entry.bounds,
        layers,
        is_pad: matches!(entry.item, Item::Pad(..)),
    })
}

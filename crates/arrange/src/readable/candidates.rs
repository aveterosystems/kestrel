//! The most promising places for one block, out of every place on the paper, by an estimate.

use std::ops::Range;

use super::blocks::Variant;
use super::estimate::{Estimate, Wires};
use super::flood::Flood;
use super::joining::furthest;
use super::placing::Limits;
use super::scene::Scene;
use super::sketch::{Sketch, Spot};
use crate::circuit::NetKind;
use crate::squares::{Area, Cell};

/// The longest wire that a place is chosen for. Beyond that, a name costs about as much.
const WORTHWHILE: i32 = 36;
/// How far from the rest a block may stand, besides its own size.
const AROUND: i32 = 12;

/// Paper to reckon on, one for each net of a block, kept to save memory.
#[derive(Default)]
pub(super) struct Floods(Vec<Flood>);

impl Floods {
    pub fn first(&mut self) -> &mut Flood {
        self.at(0)
    }

    fn at(&mut self, n: usize) -> &mut Flood {
        while self.0.len() <= n {
            self.0.push(Flood::default());
        }
        &mut self.0[n]
    }
}

/// The best places for a block with what they seem to cost, cheapest first.
pub(super) fn candidates(
    sketch: &Sketch,
    scene: &Scene,
    floods: &mut Floods,
    block: usize,
    limits: Limits,
) -> Vec<(i32, Spot)> {
    let around = sketch.area(scene);
    let known = spread(sketch, scene, floods, block, limits.most);
    let variants = &scene.blocks[block].variants;
    let widest = variants.iter().map(|v| v.area().size()).map(|size| size.x.max(size.y));
    let in_reach = around.grown(widest.max().unwrap_or(0) + AROUND + limits.air + 1);
    let [taken, held] = sketch.canvas.sums(in_reach);
    let estimate = Estimate {
        scene,
        nets: std::iter::zip(known, &floods.0).collect(),
        taken,
        held,
        around,
        owner: owner(sketch, scene, block),
        hangs: scene.blocks[block].hangs,
        air: if variants[0].joints.len() > 2 { limits.air } else { 0 },
    };
    let mut best = Best {
        spots: Vec::new(),
        most: limits.most,
        tries: limits.tries,
    };
    for alike in scene.blocks[block].alike() {
        best.look(&estimate, variants, alike);
    }
    best.spots
}

/// Lets wires spread from each net of a block that is on the paper already, and tells which those are.
fn spread(sketch: &Sketch, scene: &Scene, floods: &mut Floods, block: usize, most: i32) -> Vec<usize> {
    let mut known = Vec::new();
    for &net in &scene.blocks[block].nets {
        let parts = sketch.parts(scene, net).into_iter();
        let cells: Vec<Cell> = parts.flat_map(|part| part.cells).collect();
        if !cells.is_empty() {
            let hangs = scene.blocks[block]
                .hangs
                .filter(|hangs| hangs.net == net)
                .map_or(0, |hangs| hangs.cost);
            let furthest = (furthest(scene, net) + hangs).min(most).clamp(0, WORTHWHILE);
            let flood = floods.at(known.len());
            flood.run(&sketch.canvas, net, &cells, furthest, None, |_| true);
            known.push(net);
        }
    }
    known
}

/// The best places so far, by what they seem to cost.
struct Best {
    spots: Vec<(i32, Spot)>,
    most: i32,
    tries: usize,
}

impl Best {
    /// What a place has to stay below to be one of them.
    fn most(&self) -> i32 {
        self.spots.get(self.tries - 1).map_or(self.most, |last| last.0)
    }

    /// Looks at every place for variants that differ in their texts alone.
    fn look(&mut self, estimate: &Estimate, variants: &[Variant], alike: Range<usize>) {
        let these = &variants[alike.clone()];
        let area = these.iter().fold(Area::EMPTY, |all, v| all.union(v.area()));
        let places = Area {
            min: estimate.around.min - area.size() - Cell::new(AROUND, AROUND) - area.min,
            max: estimate.around.max + Cell::new(AROUND, AROUND) - area.min,
        };
        let wires = Wires::of(&estimate.joints(&these[0]), places);
        let least = these.iter().map(|v| v.cost).min().unwrap_or(0);
        for (at, &wires) in std::iter::zip(places.cells(), &wires.costs) {
            if wires + least >= self.most() {
                continue;
            }
            for variant in alike.clone() {
                if let Some((cost, own)) = estimate.of(&variants[variant], wires, at, self.most()) {
                    self.keep(cost, Spot { variant, at, cost: own });
                }
            }
        }
    }

    fn keep(&mut self, cost: i32, spot: Spot) {
        let place = self.spots.partition_point(|other| other.0 <= cost);
        self.spots.insert(place, (cost, spot));
        self.spots.truncate(self.tries);
    }
}

/// The largest block on the same supply, for one that has no signals.
fn owner(sketch: &Sketch, scene: &Scene, block: usize) -> Option<Area> {
    let nets = &scene.blocks[block].nets;
    if nets.iter().any(|&net| !scene.is_supply(net)) {
        return None;
    }
    let placed = (0..scene.blocks.len()).filter_map(|n| Some((n, sketch.variant(scene, n)?)));
    let is_supply = |net: &usize| scene.nets[*net].kind == NetKind::Supply;
    let shared = |n: usize| nets.intersection(&scene.blocks[n].nets).any(is_supply);
    let sharing = placed.filter(|(n, _)| shared(*n));
    let largest = sharing.max_by_key(|(n, (variant, _))| (variant.joints.len(), std::cmp::Reverse(*n)));
    largest.map(|(_, (variant, spot))| variant.area().moved(spot.at))
}

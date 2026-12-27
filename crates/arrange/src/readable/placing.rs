//! Finding the place for one block: every place on the paper is looked at by an estimate, and the best of them are
//! tried with their wires.

use super::blocks::{Joint, Variant};
use super::canvas::Sums;
use super::costs::{BEND, HELD};
use super::flood::Flood;
use super::joining::{furthest, join};
use super::scene::Scene;
use super::sketch::{Sketch, Spot};
use crate::circuit::NetKind;
use crate::squares::{Area, Cell, Way};

/// How many places are tried with their wires.
const TRIED: usize = 8;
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

/// Puts a block where the whole drawing gets best. A large one stays `air` away from all others. `None` when there is no room at all.
pub(super) fn place(sketch: &Sketch, scene: &Scene, floods: &mut Floods, block: usize, air: i32) -> Option<Sketch> {
    let around = sketch.area(scene);
    if around.is_empty() {
        let variant = &scene.blocks[block].variants[0];
        let middle = Cell::new(sketch.canvas.size.x / 2, sketch.canvas.size.y / 2);
        let size = variant.area().size();
        let at = middle - Cell::new(size.x / 2, size.y / 2) - variant.area().min;
        return Some(with(
            sketch,
            scene,
            floods.first(),
            block,
            Spot {
                variant: 0,
                at,
                cost: 0,
            },
        ));
    }
    let mut best: Option<(i32, Sketch)> = None;
    for spot in candidates(sketch, scene, floods, block, air) {
        let tried = with(sketch, scene, floods.first(), block, spot);
        let cost = tried.cost(scene);
        if best.as_ref().is_none_or(|best| cost < best.0) {
            best = Some((cost, tried));
        }
    }
    best.map(|best| best.1)
}

/// The drawing with a block in a place, and everything joined that can be.
fn with(sketch: &Sketch, scene: &Scene, flood: &mut Flood, block: usize, spot: Spot) -> Sketch {
    let mut sketch = sketch.clone();
    sketch.put(scene, block, spot);
    let mut nets: Vec<usize> = scene.blocks[block].nets.iter().copied().collect();
    // Wires between few pins have the fewest ways to go, and supplies can go anywhere.
    nets.sort_by_key(|&net| (scene.is_supply(net), scene.nets[net].blocks.len(), net));
    for net in nets {
        join(&mut sketch, scene, flood, net);
    }
    sketch
}

/// The estimate for one block on one drawing.
struct Estimate<'a> {
    scene: &'a Scene<'a>,
    /// What it costs to come to a place from each net that is on the paper already.
    nets: Vec<(usize, &'a Flood)>,
    taken: Sums,
    held: Sums,
    around: Area,
    /// Where the block belongs that has nothing but supplies.
    owner: Option<Area>,
    air: i32,
}

fn candidates(sketch: &Sketch, scene: &Scene, floods: &mut Floods, block: usize, air: i32) -> Vec<Spot> {
    let around = sketch.area(scene);
    let mut known = Vec::new();
    for &net in &scene.blocks[block].nets {
        let cells: Vec<Cell> = sketch
            .parts(scene, net)
            .into_iter()
            .flat_map(|part| part.cells)
            .collect();
        if !cells.is_empty() {
            floods
                .at(known.len())
                .run(&sketch.canvas, net, &cells, furthest(scene, net), |_| true);
            known.push(net);
        }
    }
    let [taken, held] = sketch.canvas.sums();
    let estimate = Estimate {
        scene,
        nets: std::iter::zip(known, &floods.0).collect(),
        taken,
        held,
        around,
        owner: owner(sketch, scene, block),
        air: if scene.blocks[block].variants[0].joints.len() > 2 {
            air
        } else {
            0
        },
    };
    let mut best: Vec<(i32, Spot)> = Vec::new();
    for (n, variant) in scene.blocks[block].variants.iter().enumerate() {
        let size = variant.area().size();
        let first = around.min - size - Cell::new(AROUND, AROUND) - variant.area().min;
        let last = around.max + Cell::new(AROUND, AROUND) - variant.area().min;
        for at in (Area { min: first, max: last }).cells() {
            let most = if best.len() < TRIED {
                i32::MAX
            } else {
                best[TRIED - 1].0
            };
            if let Some((cost, own)) = estimate.of(variant, at, most) {
                let place = best.partition_point(|other| other.0 <= cost);
                best.insert(
                    place,
                    (
                        cost,
                        Spot {
                            variant: n,
                            at,
                            cost: own,
                        },
                    ),
                );
                best.truncate(TRIED);
            }
        }
    }
    best.into_iter().map(|(_, spot)| spot).collect()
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

impl Estimate<'_> {
    /// What the drawing would cost more with a variant in a place, and how much of that is for the place itself.
    /// `None` if it does not fit there or costs `most` or more.
    fn of(&self, variant: &Variant, at: Cell, most: i32) -> Option<(i32, i32)> {
        let mut cost = variant.cost;
        for joint in &variant.joints {
            cost += self.joint(joint, at);
            if cost >= most {
                return None;
            }
        }
        let area = variant.area().moved(at);
        let whole = self.around.union(area).size() - self.around.size();
        cost += (whole.x + whole.y) / 3;
        let own = variant.cost + self.owner.map_or(0, |owner| gap(&owner, &area) / 2);
        cost += own - variant.cost;
        if cost >= most || !self.fits(variant, at) || self.air > 0 && self.taken.over(area.grown(self.air)) > 0 {
            return None;
        }
        let held: i32 = variant.solid.iter().map(|solid| self.held.over(solid.moved(at))).sum();
        let close = self.taken.over(area.grown(1)) / 2;
        let cost = cost + held * HELD + close;
        (cost < most).then_some((cost, own + close))
    }

    fn fits(&self, variant: &Variant, at: Cell) -> bool {
        let is_free = |area: Area| self.taken.over(area.moved(at)) == 0;
        let mut wires = variant.wires.iter().flat_map(|wire| wire.1.windows(2));
        self.taken.holds(variant.area().moved(at))
            && variant.solid.iter().all(|&solid| is_free(solid))
            && wires.all(|pair| is_free(Area::around([pair[0], pair[1]])))
    }

    fn joint(&self, joint: &Joint, at: Cell) -> i32 {
        let known = self.nets.iter().find(|net| net.0 == joint.net);
        let wire = known.and_then(|(_, flood)| {
            let places = joint.places.iter().map(|&(cell, way)| (cell + at, way.back()));
            places.filter_map(|(cell, way)| flood.cost(cell, way)).min()
        });
        let net = &self.scene.nets[joint.net];
        // A wire that is too short for the name of the net gets it in a worse place.
        let least = if net.is_named && !self.scene.is_supply(joint.net) {
            net.name_length()
        } else {
            0
        };
        let wire = wire.map(|wire| wire.max(least));
        let by_name = if self.scene.is_supply(joint.net) {
            let ways = net.flags.iter().map(|flag| flag.way);
            let turns = |way: Way, out: Way| match () {
                () if way == out => 0,
                () if way == out.back() => 2 * BEND + 4,
                () => BEND + 1,
            };
            let turned = ways.flat_map(|way| joint.places.iter().map(move |place| turns(way, place.1)));
            net.flag_cost + turned.min().unwrap_or(0)
        } else if known.is_some() {
            2 * net.flag_cost
        } else {
            0
        };
        wire.map_or(by_name, |wire| wire.min(by_name))
    }
}

/// How far two areas are apart.
fn gap(a: &Area, b: &Area) -> i32 {
    let apart = |a: (i32, i32), b: (i32, i32)| (b.0 - a.1).max(a.0 - b.1).max(0);
    apart((a.min.x, a.max.x), (b.min.x, b.max.x)) + apart((a.min.y, a.max.y), (b.min.y, b.max.y))
}

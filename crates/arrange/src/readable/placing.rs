//! Finding the place for one block: every place on the paper is looked at by an estimate, and the best of them are
//! tried with their wires.

use super::blocks::{Joint, Variant};
use super::canvas::Sums;
use super::costs::{BEND, HELD};
use super::flood::Flood;
use super::joining::{furthest, join};
use super::scene::{Scene, SceneNet};
use super::sketch::{Sketch, Spot};
use crate::circuit::NetKind;
use crate::squares::{Area, Cell, Way};

/// How many places are tried with their wires.
const TRIED: usize = 8;
/// A block with more joints than this is looked at in every second row and column first, and then around the best of
/// these places.
const LARGE: usize = 12;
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
                .run(&sketch.canvas, net, &cells, furthest(scene, net), None, |_| true);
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
    let mut best = Best::default();
    for (n, variant) in scene.blocks[block].variants.iter().enumerate() {
        let joints = estimate.joints(variant);
        let size = variant.area().size();
        let first = around.min - size - Cell::new(AROUND, AROUND) - variant.area().min;
        let last = around.max + Cell::new(AROUND, AROUND) - variant.area().min;
        let is_large = variant.joints.len() > LARGE;
        let is_looked_at = |at: &Cell| !is_large || (at.x - first.x) % 2 == 0 && (at.y - first.y) % 2 == 0;
        for at in (Area { min: first, max: last }).cells().filter(is_looked_at) {
            best.look(&estimate, &joints, (n, variant), at);
        }
        if is_large {
            for (_, spot) in best.0.clone().into_iter().filter(|spot| spot.1.variant == n) {
                let around = Area {
                    min: spot.at,
                    max: spot.at,
                }
                .grown(1);
                around
                    .cells()
                    .filter(|at| *at != spot.at)
                    .for_each(|at| best.look(&estimate, &joints, (n, variant), at));
            }
        }
    }
    best.0.into_iter().map(|(_, spot)| spot).collect()
}

/// The best places so far, by what they cost.
#[derive(Default)]
struct Best(Vec<(i32, Spot)>);

impl Best {
    fn look(&mut self, estimate: &Estimate, joints: &Joints, (n, variant): (usize, &Variant), at: Cell) {
        let count = if variant.joints.len() > LARGE { TRIED / 2 } else { TRIED };
        let most = self.0.get(count - 1).map_or(i32::MAX, |last| last.0);
        if let Some((cost, own)) = estimate.of(variant, joints, at, most) {
            let place = self.0.partition_point(|other| other.0 <= cost);
            self.0.insert(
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
            self.0.truncate(count);
        }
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

impl Estimate<'_> {
    /// What the drawing would cost more with a variant in a place, and how much of that is for the place itself.
    /// `None` if it does not fit there or costs `most` or more.
    fn of(&self, variant: &Variant, joints: &Joints, at: Cell, most: i32) -> Option<(i32, i32)> {
        let area = variant.area().moved(at);
        let is_taken = |solid: &Area| self.taken.over(solid.moved(at)) > 0;
        if !self.taken.holds(area)
            || variant.largest.as_ref().is_some_and(is_taken)
            || self.air > 0 && self.taken.over(area.grown(self.air)) > 0
        {
            return None;
        }
        let whole = self.around.union(area).size() - self.around.size();
        let mut cost = variant.cost + joints.by_name + (whole.x + whole.y) / 3;
        for (flood, joint, by_name, least) in &joints.by_wire {
            if cost >= most {
                return None;
            }
            let places = joint.places.iter().map(|&(cell, way)| (cell + at, way.back()));
            let wire = places.filter_map(|(cell, way)| flood.cost(cell, way)).min();
            cost += wire.map_or(*by_name, |wire| wire.max(*least).min(*by_name));
        }
        let own = variant.cost + self.owner.map_or(0, |owner| owner.gap(&area) / 2);
        cost += own - variant.cost;
        if cost >= most || !self.fits(variant, at) {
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
        variant.solid.iter().all(|&solid| is_free(solid)) && wires.all(|pair| is_free(Area::around([pair[0], pair[1]])))
    }

    /// What the joints of a variant cost, as far as it doesn't matter where it stands.
    fn joints<'b>(&'b self, variant: &'b Variant) -> Joints<'b> {
        let mut joints = Joints::default();
        for joint in &variant.joints {
            let net = &self.scene.nets[joint.net];
            let known = self.nets.iter().find(|net| net.0 == joint.net);
            let is_supply = self.scene.is_supply(joint.net);
            let by_name = match known {
                _ if is_supply => net.flag_cost + turned(net, joint),
                Some(_) => 2 * net.flag_cost,
                None => 0,
            };
            // A wire that is too short for the name of the net gets it in a worse place.
            let least = if net.is_named && !is_supply {
                net.name_length()
            } else {
                0
            };
            match known {
                Some((_, flood)) => joints.by_wire.push((flood, joint, by_name, least)),
                None => joints.by_name += by_name,
            }
        }
        joints
    }
}

/// The joints of a variant, for one position after another.
#[derive(Default)]
struct Joints<'a> {
    /// What all the joints cost that no wire can come to.
    by_name: i32,
    /// The others with what they cost by name, and what a wire costs at least.
    by_wire: Vec<(&'a Flood, &'a Joint, i32, i32)>,
}

/// What it costs to turn from a joint to the way that the symbol of its supply points.
fn turned(net: &SceneNet, joint: &Joint) -> i32 {
    let turns = |way: Way, out: Way| match () {
        () if way == out => 0,
        () if way == out.back() => 2 * BEND + 4,
        () => BEND + 1,
    };
    let ways = net.flags.iter().filter(|flag| !flag.is_label).map(|flag| flag.way);
    let all = ways.flat_map(|way| joint.places.iter().map(move |place| turns(way, place.1)));
    all.min().unwrap_or(0)
}

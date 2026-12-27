//! What a block would cost in every place on the paper, before any wire is drawn.

use super::blocks::{Hanging, Joint, Variant};
use super::costs::{BEND, HELD};
use super::flood::Flood;
use super::scene::{Scene, SceneNet};
use super::sums::Sums;
use crate::squares::{Area, Cell, Way};

/// The estimate for one block on one drawing.
pub(super) struct Estimate<'a> {
    pub scene: &'a Scene<'a>,
    /// What it costs to come to a place from each net that is on the paper already.
    pub nets: Vec<(usize, &'a Flood)>,
    pub taken: Sums,
    pub held: Sums,
    pub around: Area,
    /// Where the block belongs that has nothing but supplies.
    pub owner: Option<Area>,
    pub air: i32,
    pub hangs: Option<Hanging>,
}

impl Estimate<'_> {
    /// What the drawing would cost more with a variant in a place, and how much of that is for the place itself.
    /// `wires` is the part of it for its wires and names. `None` if it doesn't fit there or costs `most` or more.
    pub fn of(&self, variant: &Variant, wires: i32, at: Cell, most: i32) -> Option<(i32, i32)> {
        let area = variant.area().moved(at);
        let whole = self.around.union(area).size() - self.around.size();
        let own = variant.cost + self.owner.map_or(0, |owner| owner.gap(&area) / 2);
        let cost = wires + own + (whole.x + whole.y) / 3;
        if cost >= most || !self.fits(variant, area, at) {
            return None;
        }
        let held: i32 = variant.solid.iter().map(|solid| self.held.over(solid.moved(at))).sum();
        let close = self.taken.over(area.grown(1)) / 2;
        let cost = cost + held * HELD + close;
        (cost < most).then_some((cost, own + close))
    }

    fn fits(&self, variant: &Variant, area: Area, at: Cell) -> bool {
        let is_free = |area: Area| self.taken.over(area.moved(at)) == 0;
        let mut wires = variant.wires.iter().flat_map(|wire| wire.1.windows(2));
        self.taken.holds(area)
            && variant.largest.is_none_or(is_free)
            && (self.air == 0 || self.taken.over(area.grown(self.air)) == 0)
            && variant.solid.iter().all(|&solid| is_free(solid))
            && wires.all(|pair| is_free(Area::around([pair[0], pair[1]])))
    }

    /// What the joints of a variant cost, as far as it doesn't matter where it stands.
    pub fn joints<'b>(&'b self, variant: &'b Variant) -> Joints<'b> {
        let mut joints = Joints::default();
        for joint in &variant.joints {
            let net = &self.scene.nets[joint.net];
            let known = self.nets.iter().find(|net| net.0 == joint.net);
            let is_supply = self.scene.is_supply(joint.net);
            let hangs = self
                .hangs
                .filter(|hangs| hangs.net == joint.net)
                .map_or(0, |hangs| hangs.cost);
            let by_name = match known {
                _ if is_supply => net.flag_cost + turned(net, joint) + hangs,
                Some(_) => 2 * net.flag_cost + hangs,
                None => 0,
            };
            // A wire that is too short for the name of the net gets it in a worse place.
            let least = if net.is_named && !is_supply {
                net.name_length()
            } else {
                0
            };
            joints.by_name += by_name;
            if let Some((_, flood)) = known {
                joints.by_wire.push((flood, joint, by_name, least));
            }
        }
        joints
    }
}

/// The joints of a variant, for one position after another.
#[derive(Default)]
pub(super) struct Joints<'a> {
    /// What they cost if all go by name.
    by_name: i32,
    /// Those that a wire can come to, with what they cost by name, and what a wire costs at least.
    by_wire: Vec<(&'a Flood, &'a Joint, i32, i32)>,
}

/// What the wires and names of a block cost in each place, row by row.
pub(super) struct Wires {
    pub costs: Vec<i32>,
}

impl Wires {
    /// Only where the wire of a net comes to is anything to be saved over its name, so that is all that's looked at.
    pub fn of(joints: &Joints, places: Area) -> Self {
        let size = places.size();
        let mut costs = vec![joints.by_name; (size.x * size.y) as usize];
        let mut best = vec![i32::MAX; costs.len()];
        let mut seen = Vec::new();
        for (flood, joint, by_name, least) in &joints.by_wire {
            for &(cell, way) in &joint.places {
                for (reached, cost) in flood.reached(way.back()) {
                    let (at, cost) = (reached - cell - places.min, cost.max(*least));
                    if cost >= *by_name || at.x < 0 || at.y < 0 || at.x >= size.x || at.y >= size.y {
                        continue;
                    }
                    let place = (at.y * size.x + at.x) as usize;
                    if best[place] == i32::MAX {
                        best[place] = *by_name;
                        seen.push(place);
                    }
                    if cost < best[place] {
                        costs[place] -= best[place] - cost;
                        best[place] = cost;
                    }
                }
            }
            seen.drain(..).for_each(|place| best[place] = i32::MAX);
        }
        Self { costs }
    }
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

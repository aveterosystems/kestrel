//! Finding the place for one block: the best `candidates` are tried with their wires.

use super::candidates::{Floods, candidates};
use super::flood::Flood;
use super::joining::join;
use super::scene::Scene;
use super::sketch::{Raised, Route, Sketch, Spot};
use crate::squares::Cell;

/// How much dearer than the best one a place has to seem so that it isn't tried any more.
const SURE: i32 = 4;

/// How a block may be placed.
#[derive(Clone, Copy)]
pub(super) struct Limits {
    /// How far a large one stays away from all others.
    pub air: i32,
    /// Places that seem to cost this much or more aren't looked at any closer.
    pub most: i32,
    /// How many places are tried with their wires.
    pub tries: usize,
}

/// Puts a block where the whole drawing gets best. Leaves it out and says so when there is no room within the limits.
pub(super) fn place(sketch: &mut Sketch, scene: &Scene, floods: &mut Floods, block: usize, limits: Limits) -> bool {
    let around = sketch.area(scene);
    if around.is_empty() {
        let variant = &scene.blocks[block].variants[0];
        let middle = Cell::new(sketch.canvas.size.x / 2, sketch.canvas.size.y / 2);
        let size = variant.area().size();
        let at = middle - Cell::new(size.x / 2, size.y / 2) - variant.area().min;
        let spot = Spot {
            variant: 0,
            at,
            cost: 0,
        };
        put(sketch, scene, floods.first(), block, spot);
        return true;
    }
    if let Some(hangs) = scene.blocks[block].hangs
        && let Some(on) = hangs.on
        && let Some(owner) = scene.blocks.iter().position(|block| block.pieces.contains(&on))
    {
        sketch.open(scene, hangs.net, owner);
    }
    let before = sketch.cost(scene);
    let (then, routes, flags) = (sketch.canvas.now(), sketch.routes.len(), sketch.flags.len());
    let mut best: Option<Tried> = None;
    for (seems, spot) in candidates(sketch, scene, floods, block, limits) {
        if best.as_ref().is_some_and(|best| before + seems > best.cost + SURE) {
            break;
        }
        put(sketch, scene, floods.first(), block, spot);
        let tried = Tried {
            cost: sketch.cost(scene),
            spot,
            routes: sketch.routes.split_off(routes),
            flags: sketch.flags.split_off(flags),
        };
        sketch.canvas.back_to(then);
        if best.as_ref().is_none_or(|best| tried.cost < best.cost) {
            best = Some(tried);
        }
    }
    sketch.spots[block] = None;
    let Some(best) = best else { return false };
    sketch.put(scene, block, best.spot);
    best.routes.into_iter().for_each(|route| sketch.draw(route));
    best.flags.into_iter().for_each(|flag| sketch.raise(scene, flag));
    true
}

/// A place that was tried, with the wires and flags that it took.
struct Tried {
    cost: i32,
    spot: Spot,
    routes: Vec<Route>,
    flags: Vec<Raised>,
}

/// Puts a block in a place and joins everything that can be.
fn put(sketch: &mut Sketch, scene: &Scene, flood: &mut Flood, block: usize, spot: Spot) {
    sketch.put(scene, block, spot);
    let mut nets: Vec<usize> = scene.blocks[block].nets.iter().copied().collect();
    // Wires between few pins have the fewest ways to go, and supplies can go anywhere.
    nets.sort_by_key(|&net| (scene.is_supply(net), scene.nets[net].blocks.len(), net));
    for net in nets {
        join(sketch, scene, flood, net);
    }
}

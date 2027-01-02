//! What is asked of a board without laying anything: how easy it is to route, and which pads nothing can lead to.

use std::collections::BTreeMap;

use crate::many::board::now::Now;
use crate::many::nets::shut::ShutIn;
use crate::many::passes::{Pass, nets_of};
use crate::many::{ManyOptions, Rough, Watch};
use crate::route::Laid;
use crate::world::World;

/// What a short go gives. It says which of two boards is easier to route, as those that are hard for a short go are hard
/// for a long one too. `None` when it was stopped.
pub(super) fn rough(world: &World, options: &ManyOptions, watch: &Watch) -> Option<Rough> {
    let nets = nets_of(world, options);
    let now = Now::new(world, &Laid::default(), watch)?;
    let left = now.open(&nets);
    if left.is_empty() {
        return Some(Rough::default());
    }
    let mut pass = Pass::new(options, watch, (&now, &left), &nets);
    if pass.layers.is_empty() {
        return Some(Rough {
            open: now.missing(&left),
            cost: 0,
        });
    }
    let plan = pass.plan(&mut BTreeMap::new(), None, None)?;
    let go = pass.goes(&plan).brief()?;
    Some(Rough {
        open: go.open + plan.left_out.count,
        cost: go.length(&plan.ground),
    })
}

/// Only what the first round says, as the others don't change it. `None` when it was stopped.
pub(super) fn shut_in(world: &World, options: &ManyOptions, watch: &Watch) -> Option<Vec<ShutIn>> {
    let nets = nets_of(world, options);
    let now = Now::new(world, &Laid::default(), watch)?;
    let left = now.open(&nets);
    let mut pass = Pass::new(options, watch, (&now, &left), &nets);
    if left.is_empty() || pass.layers.is_empty() {
        return Some(Vec::new());
    }
    Some(pass.plan(&mut BTreeMap::new(), None, None)?.left_out.why)
}

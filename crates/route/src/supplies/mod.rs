//! Outlines of copper areas for the supplies of a placed board, before anything is routed.
//!
//! The steps follow SPROUT (R. Bairamkulov, A. Roy, M. Nagarajan, V. Srinivas and E. G. Friedman, "SPROUT: Smart
//! Power ROUting Tool for Board-Level Exploration and Prototyping", DAC 2021): the free space of a layer becomes a grid,
//! the cheapest ways between the pads of a net are the seed of its area, and that grows. Here it grows by the width that
//! the current needs, in boxes along the ways and not cell by cell, so that its edges stay straight.
//!
//! - `cells`: the grid, and what can be done with the cells of it that are in
//! - `free`: where a net may have copper, and what an area would be in the way of
//! - `ways`: the cheapest way from an area to a pad
//! - `strips`: a way as boxes of an even width
//! - `plan`: the area of one net
//! - `shape`: straight edges and the outline

mod cells;
mod free;
mod plan;
mod shape;
mod strips;
#[cfg(test)]
mod tests;
mod ways;

use ecad_model::{LayerId, NetId, Nm, Polygon};

use self::cells::Cells;
use self::free::Layout;
use self::plan::Plan;
use crate::world::World;

/// A net that an area is wanted for.
#[derive(Clone, Debug, PartialEq)]
pub struct SupplyNet {
    pub net: NetId,
    /// The current it carries, or 0 where nobody has said.
    pub amps: f64,
    /// The pads that its current comes from and goes to, by the places of the part and the pad. What feeds it comes
    /// first.
    pub carrying: Vec<(u32, u32)>,
}

/// The outline of an area.
#[derive(Clone, Debug, PartialEq)]
pub struct SupplyArea {
    pub net: NetId,
    pub layer: LayerId,
    pub outline: Polygon,
    /// The pads of small parts that its current goes through, or that it reaches from one side only. They are to be
    /// joined solid, as spokes would choke the current or find no room.
    pub solid: Vec<(u32, u32)>,
}

/// Where areas may lie on a layer.
#[derive(Clone, Debug)]
pub struct SupplyRoom<'a> {
    pub layer: LayerId,
    /// The outline of the largest area the board has room for.
    pub over_all: &'a Polygon,
    /// What they stay off, such as the space round an antenna.
    pub keep_off: &'a [Polygon],
    /// From the copper of others.
    pub clearance: Nm,
}

/// Outlines on one layer, in the order of the nets, those with most current first. A net whose pads can't be joined
/// there has none.
pub fn supply_areas(world: &World, room: &SupplyRoom, nets: &[SupplyNet]) -> Vec<Option<SupplyArea>> {
    let layout = Layout::new(world, room, nets);
    // Every net gets its way first, so that none is shut out by another that spreads.
    let mut plans: Vec<Plan> = Vec::new();
    for net in nets {
        let taken = others(&plans, None, &layout);
        plans.push(Plan::new(&layout, net, &taken));
    }
    for n in 0..plans.len() {
        let taken = others(&plans, Some(n), &layout);
        plans[n].spread(&taken);
    }
    plans.iter().map(|plan| plan.area(room.layer)).collect()
}

/// The cells of the other nets, with the gap that stays between two areas.
fn others(plans: &[Plan], but: Option<usize>, layout: &Layout) -> Cells {
    let all = plans.iter().enumerate().filter(|(n, _)| Some(*n) != but);
    all.fold(Cells::none(layout.sheet()), |all, (_, plan)| all.or(&plan.shape))
        .grown(1)
}

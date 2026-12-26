//! Which pads of a part are fanned out, and why the others are not.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerId, NetId, Nm, Pad, PadKind, Point, ViaSpan};
use ecad_rules::ItemId;
use ecad_rules::shape::{self, Outline};

use super::NotFanned;
use super::part::has_copper;
use crate::world::World;

/// A pad that is to get a track and a via.
#[derive(Clone, Debug)]
pub(super) struct Chosen {
    /// Where it is in the part's list.
    pub pad: usize,
    pub net: NetId,
    /// The copper layer it is soldered on.
    pub layer: LayerId,
    /// Its middle on the board.
    pub at: Point,
    /// Its middle in the part's own coordinates.
    pub local: Point,
    /// Its longer side.
    pub size: Nm,
}

/// Each pad of the part that was asked for, chosen or with why not. `only` names pads to take alone; empty
/// takes all of them.
pub(super) fn choose(
    world: &World,
    footprint: &Footprint,
    only: &[Arc<str>],
    via: ViaSpan,
) -> Vec<(usize, Result<Chosen, NotFanned>)> {
    let pads_of_nets = pads_of_nets(world.board());
    let asked = |pad: &Pad| only.is_empty() || only.contains(&pad.number);
    let pads = footprint
        .pads
        .iter()
        .enumerate()
        .filter(|(_, pad)| has_copper(pad) && asked(pad));
    pads.map(|(n, pad)| (n, chosen(world, footprint, n, pad, via, &pads_of_nets)))
        .collect()
}

fn chosen(
    world: &World,
    footprint: &Footprint,
    n: usize,
    pad: &Pad,
    via: ViaSpan,
    pads_of_nets: &HashMap<NetId, usize>,
) -> Result<Chosen, NotFanned> {
    if pad.net == NetId::NONE {
        return Err(NotFanned::NoNet);
    }
    if pad.kind != PadKind::Smd {
        return Err(NotFanned::HasHole);
    }
    if pads_of_nets.get(&pad.net).copied().unwrap_or(0) < 2 {
        return Err(NotFanned::AloneOnNet);
    }
    let layer = pad.layers.iter().find(|&l| world.copper().contains(l));
    let layer = layer.ok_or(NotFanned::HasHole)?;
    if !via.joins(layer, layer) {
        return Err(NotFanned::ViaMissesPad);
    }
    let at = shape::pad_centre(pad, &footprint.place);
    if is_joined(world, footprint, pad, layer) {
        return Err(NotFanned::Joined);
    }
    Ok(Chosen {
        pad: n,
        net: pad.net,
        layer,
        at,
        local: pad.at,
        size: pad.size.0.max(pad.size.1),
    })
}

/// How many pads each net has on the board.
fn pads_of_nets(board: &Board) -> HashMap<NetId, usize> {
    let mut count = HashMap::new();
    for pad in board.footprints.iter().flat_map(|f| &f.pads) {
        *count.entry(pad.net).or_insert(0) += 1;
    }
    count
}

/// Whether a track or via of its net touches the pad already.
fn is_joined(world: &World, footprint: &Footprint, pad: &Pad, layer: LayerId) -> bool {
    let copper = Outline::new(shape::pad(pad, &footprint.place, 0));
    let (min, max) = (copper.bounds.min, copper.bounds.max);
    let layers = std::iter::once(layer).collect();
    world.near(min, max, 0, layers).any(|n| {
        let thing = world.thing(n);
        let is_laid = matches!(thing.id, ItemId::Track(_) | ItemId::Via(_));
        is_laid && thing.net == pad.net && thing.body(world.board()).copper.touches(&copper)
    })
}

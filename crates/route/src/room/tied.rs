//! What may be near a net tie: a part that joins several nets on purpose.
//!
//! The design rule check lets copper that touches the pad of its own net there be near all of the tie. It asks
//! where the two meet as well, which is left out here: the router only does what is right in any case.

use ecad_model::{Footprint, LayerId, LayerSet, NetId, Pad};
use ecad_rules::Item;
use ecad_rules::shape::{self, Near, Outline};

use super::Room;
use crate::tool::Tool;

impl Room {
    /// Whether a leg that is near a thing may be, as both belong to one net tie. `leg` is without its width.
    pub(super) fn enters_tie(&self, leg: &Outline, thing: u32, near: &Near) -> bool {
        let net = self.tool.net();
        let (part, pad) = match self.world.item(thing) {
            Some(Item::Shape(_, Some(part))) => (part, None),
            Some(Item::Pad(part, pad)) => (part, Some(pad)),
            _ => return false,
        };
        if self.keeps_off_ties || part.net_ties.is_empty() || net == NetId::NONE {
            return false;
        }
        let half = self.tool.half() as f64;
        // The drawing between the pads belongs to all their nets, and the other pads do not.
        if pad.is_some() && near.distance <= half + 1.0 {
            return false;
        }
        // The hole of a via has to be in the pad itself.
        let reach = if matches!(self.tool, Tool::Via(_)) { 1.0 } else { half };
        let is_on_pad = |layer| own_pads(part, pad, net, layer).any(|own| leg.nearest(&own, reach).is_some());
        let common = LayerSet(self.world.thing(thing).layers.0 & self.layers.0);
        common.iter().all(is_on_pad)
    }
}

/// The pads of a net that a part ties to others on a layer, or to that one pad.
fn own_pads(part: &Footprint, other: Option<&Pad>, net: NetId, layer: LayerId) -> impl Iterator<Item = Outline> {
    let is_tied = move |pad: &&Pad| {
        let groups = part.net_ties.iter();
        let mut groups = groups.filter(|group| other.is_none_or(|other| group.contains(&other.number)));
        pad.net == net && pad.layers.contains(layer) && groups.any(|group| group.contains(&pad.number))
    };
    let pads = part.pads.iter().filter(is_tied);
    pads.map(move |pad| Outline::new(shape::pad(&pad.on(layer), &part.place, 0)))
}

//! What copper joins an item to, in the names that rules use.

use ecad_connect::{ItemId as Joined, Length};
use ecad_model::Point;
use ecad_rules::ItemId;

use super::Scene;

impl Scene<'_> {
    /// Tracks, vias, pads, drawings and zones that touch an item and have its net.
    pub fn joined_to(&self, id: ItemId) -> Vec<ItemId> {
        let joined = named(id).into_iter().flat_map(|id| self.connected.joined_to(id));
        joined.map(in_rules).collect()
    }

    /// Where a track has an end that nothing meets, or a via that joins fewer than two layers.
    pub fn loose_end(&self, id: ItemId) -> Option<Point> {
        self.connected.loose_end(named(id)?)
    }

    /// How long these tracks and vias are together, without the rest of their net.
    pub fn length_of(&self, items: &[ItemId]) -> Length {
        self.connected.length_of_items(items.iter().filter_map(|&id| named(id)))
    }
}

/// `None` for what joins nothing, or is several things there.
fn named(id: ItemId) -> Option<Joined> {
    Some(match id {
        ItemId::Track(n) => Joined::Track(n as usize),
        ItemId::Via(n) => Joined::Via(n as usize),
        ItemId::Shape(n) => Joined::Shape(n as usize),
        ItemId::Pad(footprint, pad) => Joined::Pad {
            footprint: footprint as usize,
            pad: pad as usize,
        },
        _ => return None,
    })
}

fn in_rules(id: Joined) -> ItemId {
    match id {
        Joined::Track(n) => ItemId::Track(n as u32),
        Joined::Via(n) => ItemId::Via(n as u32),
        Joined::Shape(n) => ItemId::Shape(n as u32),
        Joined::Pad { footprint, pad } => ItemId::Pad(footprint as u32, pad as u32),
        Joined::Drawn { footprint, shape } => ItemId::FootprintShape(footprint as u32, shape as u32),
        Joined::Fill { zone, .. } => ItemId::Zone(zone as u32),
    }
}

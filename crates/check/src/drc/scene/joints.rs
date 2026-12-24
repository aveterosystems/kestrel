//! What copper joins an item to, in the names that rules use.

use ecad_connect::ItemId as Joined;
use ecad_rules::ItemId;

use super::Scene;

impl Scene<'_> {
    /// Tracks, vias, pads, drawings and zones that touch an item and have its net.
    pub fn joined_to(&self, id: ItemId) -> Vec<ItemId> {
        let named = match id {
            ItemId::Track(n) => Joined::Track(n as usize),
            ItemId::Via(n) => Joined::Via(n as usize),
            ItemId::Shape(n) => Joined::Shape(n as usize),
            ItemId::Pad(footprint, pad) => Joined::Pad {
                footprint: footprint as usize,
                pad: pad as usize,
            },
            _ => return Vec::new(),
        };
        self.connected.joined_to(named).into_iter().map(in_rules).collect()
    }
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

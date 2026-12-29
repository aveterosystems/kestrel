//! How much more room a leg has than it needs.

use std::collections::HashSet;

use ecad_model::{Nm, Point};
use ecad_rules::ItemId;
use ecad_rules::shape::{Core, Outline, Part};

use super::Room;

impl Room {
    /// Takes other things as gone than before. What the rules ask for is still known.
    pub fn leave_out(&mut self, items: HashSet<ItemId>) {
        if self.without != items {
            self.without = items;
            self.legs.clear();
        }
    }

    /// How much further than asked the nearest thing is from a leg, up to `most`.
    pub fn spare_beside(&mut self, a: Point, b: Point, most: Nm) -> f64 {
        let world = self.world.clone();
        let core = if a == b { Core::Point(a) } else { Core::Line(a, b) };
        let leg = Outline::new(vec![Part::new(core, 0.0)]);
        let is_watched = world.watched().has(a, b, self.tool.half());
        let mut spare = most as f64;
        for thing in world.near(a, b, self.reach + most, self.layers) {
            if self.without.contains(&world.thing(thing).id) {
                continue;
            }
            let need = self.need(thing, a, b, is_watched);
            let body = world.thing(thing).body(world.board());
            let parts = [(Some(&body.copper), need.copper), (body.hole.as_ref(), need.hole)];
            for (outline, need) in parts {
                let Some(outline) = outline.filter(|_| need > 0.0) else {
                    continue;
                };
                if let Some(near) = leg.nearest(outline, need + spare) {
                    spare = spare.min((near.distance - need).max(0.0));
                }
            }
        }
        spare
    }
}

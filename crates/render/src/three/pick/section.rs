//! What the face of the cut shows at a place.

use ecad_model::*;
use glam::DVec3;

use super::Look;
use crate::{
    board::Item,
    three::stack::{PLATING, Sheet},
};

impl Look<'_> {
    /// Copper, a barrel, or the board itself. `None` where there is nothing.
    pub(super) fn section(&self, p: DVec3) -> Option<Option<Item>> {
        let stack = &self.scene.stack;
        let slack = self.tolerance / self.scale(p) / MM as f64;
        let mut below = 0;
        let mut inside = false;
        for s in &stack.slabs {
            if let Sheet::Copper(i) = s.sheet {
                below = i;
            }
            let by = self.moved.get(below).copied().unwrap_or(0.0);
            let (top, bottom) = (s.top + by, s.bottom + by);
            inside |= (bottom..=top).contains(&p.z);
            // Copper is thin, so a miss by a few pixels still counts.
            if let Sheet::Copper(i) = s.sheet
                && (bottom - slack..=top + slack).contains(&p.z)
                && self.view.visible.contains(stack.copper[i])
            {
                let item = self.flat([stack.copper[i]].into_iter().collect(), p, 0.0);
                if item.is_some_and(|i| !matches!(i, Item::Footprint(_))) {
                    return Some(item);
                }
            }
        }
        // Between copper layers only barrels are left.
        inside.then(|| {
            let found = self.flat(stack.copper.iter().copied().collect(), p, 0.0);
            found.filter(|i| self.is_barrel(*i, p))
        })
    }

    /// Whether an item has a barrel at a place.
    fn is_barrel(&self, item: Item, p: DVec3) -> bool {
        let board = &self.scene.flat.board;
        match item {
            Item::Via(v) => board.vias.get(v as usize).is_some_and(|v| {
                let d = v.at - self.on_board(p);
                (d.x as f64).hypot(d.y as f64) < v.drill as f64 / 2.0 + PLATING * MM as f64
            }),
            Item::Pad(f, k) => {
                let pads = board.footprints.get(f as usize).map(|f| &f.pads);
                pads.and_then(|p| p.get(k as usize)).is_some_and(|p| p.drill.is_some())
            }
            _ => false,
        }
    }
}

//! The holes of a board by size, as a drill shop counts them.

use std::collections::BTreeMap;

use ecad_edit::Item;
use ecad_model::{Board, Nm, PadKind};

/// Holes of one size, all plated or none.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Holes {
    /// Width and height; the same for a round hole.
    pub size: (Nm, Nm),
    pub plated: bool,
    pub in_vias: usize,
    pub in_pads: usize,
    /// The vias, and the parts with a pad, that have a hole of this size: what choosing it selects.
    pub items: Vec<Item>,
}

impl Holes {
    pub(crate) fn count(&self) -> usize {
        self.in_vias + self.in_pads
    }
}

/// From small to large.
pub(super) fn holes(board: &Board) -> Vec<Holes> {
    let mut sizes: BTreeMap<((Nm, Nm), bool), Holes> = BTreeMap::new();
    let mut add = |size: (Nm, Nm), plated: bool, item: Item| {
        let holes = sizes.entry((size, plated)).or_insert(Holes {
            size,
            plated,
            in_vias: 0,
            in_pads: 0,
            items: vec![],
        });
        match item {
            Item::Via(_) => holes.in_vias += 1,
            _ => holes.in_pads += 1,
        }
        // A part is selected once, however many holes of the size it has.
        if holes.items.last() != Some(&item) {
            holes.items.push(item);
        }
    };
    for (f, footprint) in board.footprints.iter().enumerate() {
        for pad in &footprint.pads {
            if let Some(size) = pad.drill {
                add(size, pad.kind != PadKind::Unplated, Item::Footprint(f as u32));
            }
        }
    }
    for (v, via) in board.vias.iter().enumerate() {
        add((via.drill, via.drill), true, Item::Via(v as u32));
    }
    sizes.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;

    #[test]
    fn every_hole_is_in_one_group_and_the_groups_go_from_small_to_large() {
        let board = &example::design().board;
        let all = holes(board);
        let pads = board.footprints.iter().flat_map(|f| &f.pads);
        let pads = pads.filter(|p| p.drill.is_some()).count();
        assert_eq!(all.iter().map(|h| h.in_pads).sum::<usize>(), pads);
        assert_eq!(all.iter().map(|h| h.in_vias).sum::<usize>(), board.vias.len());
        // Each part is chosen once for a size, however many holes of it it has.
        assert!(all.iter().all(|h| h.items.len() <= h.count()));
        assert!(
            all.windows(2)
                .all(|w| (w[0].size, w[0].plated) < (w[1].size, w[1].plated))
        );
        assert!(!all.is_empty());
    }
}

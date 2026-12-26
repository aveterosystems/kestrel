//! Teardrops in one step: what pads and vias ask of them, and the areas that are the teardrops.

use ecad_model::Teardrop;

use super::draft::Draft;
use super::{Error, New, add};
use crate::item::Item;

/// A pad or via that teardrops are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Anchor {
    Via(u32),
    /// A footprint, and a pad of it by its place in the list.
    Pad(u32, u32),
}

/// What the step is called.
pub(super) const fn name(adding: bool) -> &'static str {
    if adding { "Add teardrops" } else { "Remove teardrops" }
}

/// Gives the pads and vias their settings, then takes the old areas away and puts the new ones in.
pub(super) fn change(draft: &mut Draft, set: &[(Anchor, Teardrop)], remove: &[Item], new: &[New]) -> Result<(), Error> {
    for &(anchor, teardrop) in set {
        match anchor {
            Anchor::Via(n) => {
                check(draft.board.vias.len(), n, Item::Via(n))?;
                draft.via(n).teardrop = teardrop;
            }
            Anchor::Pad(f, p) => {
                check(draft.board.footprints.len(), f, Item::Footprint(f))?;
                check(draft.board.footprints[f as usize].pads.len(), p, Item::Footprint(f))?;
                draft.part(f).pads[p as usize].teardrop = teardrop;
            }
        }
    }
    for &item in remove {
        if !matches!(item, Item::Zone(n) if draft.board.zones.get(n as usize).is_some_and(|z| z.teardrop)) {
            return Err(Error::NoItem(item));
        }
    }
    draft.remove(remove.to_vec());
    add::add(draft, new).map(drop)
}

fn check(len: usize, n: u32, item: Item) -> Result<(), Error> {
    if (n as usize) < len {
        Ok(())
    } else {
        Err(Error::NoItem(item))
    }
}

//! How areas join pads.

use ecad_model::PadJoin;

use super::Error;
use super::draft::Draft;
use crate::item::Item;

pub(super) fn change(draft: &mut Draft, pads: &[(u32, u32)], to: Option<PadJoin>) -> Result<(), Error> {
    for &(part, pad) in pads {
        let there = draft.board.footprints.get(part as usize);
        if there.is_none_or(|part| part.pads.len() <= pad as usize) {
            return Err(Error::NoItem(Item::Footprint(part)));
        }
        draft.part(part).pads[pad as usize].joining.join = to;
    }
    Ok(())
}

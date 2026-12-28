//! How areas join pads: solid or by spokes, and how wide those are.

use ecad_model::PadJoining;

use super::Error;
use super::draft::Draft;
use crate::item::Item;

/// Changes what pads ask for themselves, each given as a footprint and a pad of it.
pub(super) fn change(draft: &mut Draft, pads: &[(u32, u32)], to: impl Fn(&mut PadJoining)) -> Result<(), Error> {
    for &(part, pad) in pads {
        let there = draft.board.footprints.get(part as usize);
        if there.is_none_or(|part| part.pads.len() <= pad as usize) {
            return Err(Error::NoItem(Item::Footprint(part)));
        }
        to(&mut draft.part(part).pads[pad as usize].joining);
    }
    Ok(())
}

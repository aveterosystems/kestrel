//! Back drills of vias and of the plated holes of parts, and pads marked as test points.

use ecad_model::*;

use super::Error;
use super::draft::Draft;

/// What becomes of the back drill from one side of a hole: the new one, or `None` for a hole that is left alone.
pub(super) type Redrill<'a> = &'a dyn Fn(Option<BackDrill>) -> Option<Option<BackDrill>>;

/// Changes the back drill from one side of a via, or of every plated hole of a part. Says whether the item has a hole
/// that the change is for. Sides are 0 for the top and 1 for the bottom.
pub(super) fn set_back_drill(
    draft: &mut Draft,
    item: crate::Item,
    side: usize,
    redrill: Redrill,
) -> Result<bool, Error> {
    let side = side.min(1);
    match item {
        crate::Item::Via(n) => {
            let via = &draft.board.vias[n as usize];
            let Some(machining) = drilled(via.machining.as_deref(), side, redrill) else {
                return Ok(false);
            };
            check(&draft.board, machining.as_ref(), via.span, via.drill)?;
            draft.via(n).machining = machining.map(Box::new);
        }
        crate::Item::Footprint(n) => {
            let through = (draft.board.copper().next(), draft.board.copper().last());
            let (Some(top), Some(bottom)) = through else {
                return Ok(false);
            };
            let mut changed = Vec::new();
            for (p, pad) in draft.board.footprints[n as usize].pads.iter().enumerate() {
                let Some(machining) = drilled(pad.machining.as_deref(), side, redrill).filter(|_| is_plated_hole(pad))
                else {
                    continue;
                };
                let drill = pad.drill.map_or(0, |(w, h)| w.min(h));
                check(&draft.board, machining.as_ref(), (top, bottom), drill)?;
                changed.push((p, machining));
            }
            if changed.is_empty() {
                return Ok(false);
            }
            let part = draft.part(n);
            for (p, machining) in changed {
                part.pads[p].machining = machining.map(Box::new);
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Marks every pad of a part with copper as a test point, or no longer. Pads with another use, such as fiducials,
/// keep it. Says whether the part has any pad to mark.
pub(super) fn set_test_point(draft: &mut Draft, part: u32, on: bool) -> bool {
    let markable = |pad: &Pad| {
        let has_copper = pad.kind != PadKind::Unplated && !pad.number.is_empty();
        has_copper && matches!(pad.used_as, PadUse::Plain | PadUse::TestPoint)
    };
    if !draft.board.footprints[part as usize].pads.iter().any(markable) {
        return false;
    }
    let used_as = if on { PadUse::TestPoint } else { PadUse::Plain };
    let pads = &mut draft.part(part).pads;
    pads.iter_mut()
        .filter(|pad| markable(pad))
        .for_each(|pad| pad.used_as = used_as);
    true
}

/// Whether a pad has a plated hole that a back drill can open up again.
pub fn is_plated_hole(pad: &Pad) -> bool {
    pad.kind == PadKind::Through && pad.drill.is_some()
}

/// The machining with one back drill changed, holding `None` when nothing is left of it. `None` when the hole is left
/// alone.
fn drilled(machining: Option<&Machining>, side: usize, redrill: Redrill) -> Option<Option<Machining>> {
    let mut machining = machining.copied().unwrap_or_default();
    machining.back_drills[side] = redrill(machining.back_drills[side])?;
    Some((machining != Machining::default()).then_some(machining))
}

fn check(board: &Board, machining: Option<&Machining>, span: (LayerId, LayerId), drill: Nm) -> Result<(), Error> {
    let fault = machining.and_then(|m| board.back_drill_fault(m, span, drill));
    fault.map_or(Ok(()), |why| Err(Error::Unfit(why)))
}

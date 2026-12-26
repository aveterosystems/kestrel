//! Vias in pads that are soldered, where the board allows them only filled and capped, or not at all. KiCad has no
//! such check.

use ecad_model::{ViaInPad, ViaKind};
use ecad_rules::{Answer, Item, ItemId};

use super::{Check, Finding, Kind, item_of, items, never_near};

pub(super) const VIA_IN_PAD: Check = Check {
    kinds: &[Kind::ViaInPad],
    subjects: |scene| {
        if scene.board.via_rules.in_pad == ViaInPad::Allowed {
            return Vec::new();
        }
        items(scene, |_, item| matches!(item, Item::Via(_)))
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, Item::Via(via))) = item_of(scene, subject) else {
            return;
        };
        for found in scene.rules.pads_of_via(via).iter().filter(|p| p.is_refused()) {
            let Some(pad) = pad_id(scene.board, found.footprint, found.pad) else {
                continue;
            };
            let why = match found.rule {
                ViaInPad::Refused => "the board allows no via in a pad",
                _ => "it is not filled and capped, IPC-4761 type VII",
            };
            let kind = match via.kind {
                ViaKind::Micro => "microvia",
                _ => "via",
            };
            let note = format!(
                "a {kind} in pad {} of {}, and {why}",
                found.pad.number,
                found.footprint.reference()
            );
            let asked = Answer {
                reason: found.reason,
                ..Answer::default()
            };
            out.push(
                Finding::new(Kind::ViaInPad, vec![id, pad], via.at)
                    .on(found.layer)
                    .because(&asked)
                    .noting(note),
            );
        }
    },
};

fn pad_id(board: &ecad_model::Board, footprint: &ecad_model::Footprint, pad: &ecad_model::Pad) -> Option<ItemId> {
    let part = board.footprints.iter().position(|f| std::ptr::eq(&**f, footprint))?;
    let pad = footprint.pads.iter().position(|p| std::ptr::eq(p, pad))?;
    Some(ItemId::Pad(part as u32, pad as u32))
}

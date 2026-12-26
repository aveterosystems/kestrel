//! Which pads a via is in, and whether it may be.
//!
//! A via is in a pad when its hole reaches into the copper of a pad that is soldered on the face the via comes out
//! on, as solder can then run down the hole. KiCad has no such rule.

use ecad_model::{Footprint, LayerId, Pad, PadKind, Via, ViaInPad};

use super::is_filled_and_capped;
use crate::shape::{self, Core, Outline, Part};
use crate::{Item, Reason, Rules};

/// A pad that a via is in, and whether the board allows it.
#[derive(Clone, Copy, Debug)]
pub struct InPad<'a> {
    pub footprint: &'a Footprint,
    pub pad: &'a Pad,
    /// The outer layer where the two meet.
    pub layer: LayerId,
    pub rule: ViaInPad,
    /// Whether the via is filled and capped, IPC-4761 type VII.
    pub is_filled_and_capped: bool,
    pub reason: Reason,
}

impl InPad<'_> {
    /// Whether the board does not allow it.
    pub fn is_refused(&self) -> bool {
        is_refused(self.rule, self.is_filled_and_capped)
    }
}

impl Rules {
    /// The pads soldered on a face of the board that a via's hole reaches into.
    pub fn pads_of_via<'a>(&'a self, via: &Via) -> Vec<InPad<'a>> {
        let board = self.board();
        let rule = board.via_rules.in_pad;
        let is_filled_and_capped = is_filled_and_capped(&self.cover(via));
        let hole = Outline::new(vec![Part::new(Core::Point(via.at), via.drill.max(1) as f64 / 2.0)]);
        let faces = [board.copper().next(), board.copper().last()];
        let reached = faces
            .into_iter()
            .flatten()
            .filter(|l| (via.span.0..=via.span.1).contains(l));
        let mut found = Vec::new();
        for layer in reached {
            for footprint in board.footprints.iter() {
                let soldered = footprint.pads.iter().filter(|p| is_soldered(p, layer));
                for pad in soldered {
                    let copper = Outline::new(shape::pad(pad, &footprint.place, 0));
                    if copper.touches(&hole) {
                        found.push(InPad {
                            footprint,
                            pad,
                            layer,
                            rule,
                            is_filled_and_capped,
                            reason: Reason::Board,
                        });
                    }
                }
            }
        }
        found
    }

    /// Whether the board allows a via where it stands, as the router asks before it places one.
    pub fn may_be_in_pads(&self, via: &Via) -> bool {
        self.board().via_rules.in_pad == ViaInPad::Allowed || self.pads_of_via(via).iter().all(|p| !p.is_refused())
    }

    /// Whether the board would refuse a via in this pad, as the router asks while it looks for room.
    pub fn refuses_in(&self, via: &Via, item: Item) -> bool {
        let Item::Pad(_, pad) = item else { return false };
        let reaches = pad.layers.iter().any(|l| (via.span.0..=via.span.1).contains(&l));
        let rule = self.board().via_rules.in_pad;
        is_smd(pad) && reaches && is_refused(rule, is_filled_and_capped(&self.cover(via)))
    }
}

fn is_refused(rule: ViaInPad, is_filled_and_capped: bool) -> bool {
    match rule {
        ViaInPad::Allowed => false,
        ViaInPad::FilledAndCapped => !is_filled_and_capped,
        ViaInPad::Refused => true,
    }
}

fn is_smd(pad: &Pad) -> bool {
    matches!(pad.kind, PadKind::Smd)
}

fn is_soldered(pad: &Pad, layer: LayerId) -> bool {
    is_smd(pad) && pad.layers.contains(layer)
}

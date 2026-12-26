//! Holes of vias that are deeper for their width than the board allows for their kind. KiCad has no such check.
//!
//! The depth comes from the layer stack: a drill goes through the copper at both ends, a laser stops on the last.

use ecad_model::ViaKind;
use ecad_rules::{Answer, Item};

use super::{Check, Finding, Kind, Limit, item_of, items, never_near};

/// Ratios go into findings in hundredths, as their figures are whole numbers.
pub(crate) const HUNDREDTHS: f64 = 100.0;

pub(super) const ASPECT_RATIO: Check = Check {
    kinds: &[Kind::AspectRatio],
    subjects: |scene| {
        let rules = &scene.board.via_rules;
        if rules.kinds.iter().all(|kind| kind.aspect_ratio.is_none()) {
            return Vec::new();
        }
        items(
            scene,
            |scene, item| matches!(item, Item::Via(v) if scene.board.via_rules.of(v.kind).aspect_ratio.is_some()),
        )
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, Item::Via(via))) = item_of(scene, subject) else {
            return;
        };
        let Some(ratio) = scene.rules.aspect_ratio(via).filter(|r| r.is_too_deep()) else {
            return;
        };
        let most = ratio.most.unwrap_or(0.0);
        let asked = Answer {
            reason: ratio.reason,
            ..Answer::default()
        };
        let kind = match via.kind {
            ViaKind::Through => "a through via",
            ViaKind::Blind => "a blind via",
            ViaKind::Buried => "a buried via",
            ViaKind::Micro => "a microvia",
        };
        let wanted = Limit::AtMost((most * HUNDREDTHS).round() as i64);
        let finding = Finding::new(Kind::AspectRatio, vec![id], via.at).because(&asked);
        out.push(finding.measured(wanted, ratio.found * HUNDREDTHS).noting(kind));
    },
};

//! Things on copper layers that the board does not have.
//!
//! Most of them are not in the board model, so the reader of the file lists them.

use ecad_model::{Source, Stray};
use ecad_rules::ItemId;

use super::{Check, Finding, Kind, Scene, Subject, never_near};

pub(super) const DISABLED_LAYERS: Check = Check {
    kinds: &[Kind::DisabledLayer],
    subjects: |_| vec![Subject::Board],
    reach: never_near,
    run: |scene, _, out| {
        let strays = &scene.rules.settings().strays;
        out.extend(strays.iter().filter_map(|stray| finding(scene, stray)));
    },
};

/// `None` when it went with its footprint, or was taken out.
fn finding(scene: &Scene, stray: &Stray) -> Option<Finding> {
    let board = scene.board;
    let is = |own: Source, src: Source| own.is_some() && board.origin(own) == src;
    let (items, at) = if stray.footprint.is_some() {
        let n = board.footprints.iter().position(|f| is(f.src, stray.footprint))?;
        let at = board.footprints[n].place.apply(stray.at);
        (vec![ItemId::Footprint(n as u32)], at)
    } else if &*stray.what == "via" {
        let n = board.vias.iter().position(|via| is(via.src, stray.src))?;
        (vec![ItemId::Via(n as u32)], board.vias[n].at)
    } else {
        (Vec::new(), stray.at)
    };
    let note = format!("{} on {}", stray.what, stray.layer);
    Some(Finding::new(Kind::DisabledLayer, items, at).noting(note))
}

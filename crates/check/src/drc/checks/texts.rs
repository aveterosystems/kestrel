//! Texts that are too small, too large, too thin, too thick, or the wrong way round.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_text_dims.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Side, Text};
use ecad_rules::{Constraint, Item};

use super::{Check, Finding, Kind, Measured, Scene, item_of, items, never_near, out_of_range, position};

pub(super) const TEXTS: Check = Check {
    kinds: &[
        Kind::TextHeight,
        Kind::TextThickness,
        Kind::MirroredText,
        Kind::UnmirroredText,
    ],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Text(text, _) if text.visible)),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item @ Item::Text(text, _))) = item_of(scene, subject) else {
            return;
        };
        if !scene.boundary.has(&scene.rules.outline(item, text.layer)) {
            return;
        }
        let at = position(item);
        let ask = |constraint| scene.rules.ask(constraint, item, None, Some(text.layer));
        let height = Measured::one(text.style.size.1 as f64);
        let height = out_of_range(Kind::TextHeight, vec![id], at, &ask(Constraint::TextHeight), height);
        let asked = ask(Constraint::TextThickness);
        let pen = pen(scene, item, text).map(Measured::one);
        let thickness = pen.and_then(|pen| out_of_range(Kind::TextThickness, vec![id], at, &asked, pen));
        let side = scene.board.layers.get(text.layer.0 as usize).map(|l| l.side);
        let turned = match (side, text.style.mirrored) {
            (Some(Side::Top), true) => Some(Finding::new(Kind::MirroredText, [id], at)),
            (Some(Side::Bottom), false) => Some(Finding::new(Kind::UnmirroredText, [id], at)),
            _ => None,
        };
        let found = [height, thickness, turned].into_iter().flatten();
        out.extend(found.map(|finding| finding.on(text.layer)));
    },
};

/// How wide the strokes of a text are. Letters of an outline font have none.
fn pen(scene: &Scene, item: Item, text: &Text) -> Option<f64> {
    if text.outlines.is_some() || text.style.face.is_some() {
        return None;
    }
    let drawn = Text {
        knockout: false,
        ..text.clone()
    };
    let strokes = scene.rules.outline(Item::Text(&drawn, item.footprint()), text.layer);
    strokes.parts.first().map(|stroke| stroke.radius * 2.0)
}

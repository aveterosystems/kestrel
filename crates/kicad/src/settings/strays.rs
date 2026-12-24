//! What a board file has on copper layers that the board does not have.
//!
//! Which items count is ported from `DRC_TEST_PROVIDER_MISC::testDisabledLayers` in KiCad's
//! `pcbnew/drc/drc_test_provider_misc.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Board, Point, Stray};

use crate::values::{point, shared_text};
use crate::{Node, Tree};

pub(super) fn find(tree: &Tree, board: &Board) -> Vec<Stray> {
    let mut found = Vec::new();
    for item in tree.root().args() {
        match item.head() {
            b"footprint" | b"module" => {
                let parts = item.args().filter_map(|part| stray(part, Some(item.id()), board));
                found.extend(parts);
            }
            _ => found.extend(stray(item, None, board)),
        }
    }
    found
}

fn stray(item: Node, footprint: Option<u32>, board: &Board) -> Option<Stray> {
    let layers = item.get("layer").or_else(|| item.get("layers"))?;
    let mut inner = layers.args().filter(is_inner_copper).map(shared_text);
    let layer = inner.find(|name| board.layer(name).is_none())?;
    // Pads and zones are cut down to the layers there are, and a footprint is on none itself.
    let what = match item.head() {
        b"segment" | b"arc" => "track",
        b"via" => "via",
        b"property" | b"gr_text" | b"fp_text" => "text",
        b"gr_text_box" | b"fp_text_box" => "text box",
        b"dimension" => "dimension",
        b"table" => "table",
        head if head.starts_with(b"gr_") || head.starts_with(b"fp_") => "drawing",
        _ => return None,
    };
    let corner = |list: &str| item.get(list).and_then(|pts| point(pts.arg(0)?));
    let place = ["at", "start", "center"].iter().find_map(|name| point(item.get(name)?));
    Some(Stray {
        what: what.into(),
        layer,
        at: place.or_else(|| corner("pts")).unwrap_or(Point::ZERO),
        footprint,
        src: Some(item.id()),
    })
}

/// The outer layers are always there.
fn is_inner_copper(name: &Node) -> bool {
    let name = name.text();
    let number = name.strip_prefix("In").and_then(|n| n.strip_suffix(".Cu"));
    number.is_some_and(|n| n.parse::<u8>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_on_a_missing_copper_layer_is_found() {
        let text = r#"(kicad_pcb (version 20241229) (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (2 "B.Cu" signal))
            (segment (start 1 2) (end 5 0) (width 0.2) (layer "In2.Cu"))
            (segment (start 0 0) (end 5 0) (width 0.2) (layer "In1.Cu"))
            (via blind (at 3 4) (size 0.8) (drill 0.3) (layers "F.Cu" "In3.Cu"))
            (gr_line (start 0 0) (end 5 0) (layer "User.7"))
            (zone (layer "In2.Cu") (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1))))
            (footprint "X" (layer "F.Cu") (at 60 60) (pad "1" smd rect (at 1 0) (size 1 1) (layers "In2.Cu"))
                (fp_poly (pts (xy 7 8) (xy 9 9) (xy 7 9)) (layer "In30.Cu"))))"#;
        let path = std::env::temp_dir().join(format!("strays-{}.kicad_pcb", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let loaded = crate::load_board(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let found = find(&loaded.tree, &loaded.board);
        let told = found.iter().map(|s| (&*s.what, &*s.layer, s.at, s.footprint.is_some()));
        assert_eq!(
            told.collect::<Vec<_>>(),
            [
                ("track", "In2.Cu", Point::mm(1.0, 2.0), false),
                ("via", "In3.Cu", Point::mm(3.0, 4.0), false),
                ("drawing", "In30.Cu", Point::mm(7.0, 8.0), true),
            ]
        );
    }
}

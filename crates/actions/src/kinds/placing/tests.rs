//! The way connectors look, against what their own drawings say.

use std::{path::Path, sync::Arc};

use ecad_kicad::load_footprint;
use ecad_model::*;

use super::facing::facing;

fn layers() -> Vec<Layer> {
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        kind,
        title: None,
        side: Side::Top,
    };
    vec![
        layer("F.Cu", LayerKind::Copper(CopperUse::Signal)),
        layer("B.Cu", LayerKind::Copper(CopperUse::Signal)),
        layer("F.Fab", LayerKind::Fab),
        layer("Dwgs.User", LayerKind::User),
        layer("Cmts.User", LayerKind::User),
    ]
}

#[test]
#[ignore = "needs KiCad"]
fn connectors_look_where_their_drawing_has_the_edge() {
    let folder = Path::new("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints");
    let board = Board {
        layers: Arc::new(layers()),
        ..Board::default()
    };
    let (mut right, mut wrong) = (0, vec![]);
    for library in std::fs::read_dir(folder).unwrap().flatten() {
        for file in std::fs::read_dir(library.path()).into_iter().flatten().flatten() {
            let Ok(found) = load_footprint(&file.path(), &board.layers) else {
                continue;
            };
            let part = &found.footprint;
            let Some(text) = part.texts.iter().find(|t| t.text.to_lowercase().contains("pcb edge")) else {
                continue;
            };
            let pads: Vec<Point> = part.pads.iter().map(|pad| pad.at).collect();
            let area = Rect::around(pads);
            let middle = Point::new((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
            let way = text.at - middle;
            let is = match way.x.abs() > way.y.abs() {
                true if way.x > 0 => 0.0,
                true => 180.0,
                false if way.y < 0 => 90.0,
                false => 270.0,
            };
            let found = facing(&board, part);
            let line = format!("{:?} {is} {found:?}", file.file_name());
            // Some have the text at one end of the line, and are right if the body goes over that.
            if found.angle == is || found.overhang > 0 {
                right += 1
            } else {
                wrong.push(line)
            }
        }
    }
    assert!(right > 100 && wrong.len() < 2, "{right} right\n{}", wrong.join("\n"));
}

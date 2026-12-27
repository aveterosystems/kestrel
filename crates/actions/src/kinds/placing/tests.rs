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

/// Its body reaches out furthest elsewhere, which had it placed with its wires over the board.
#[test]
fn terminal_blocks_look_where_their_wires_go_in() {
    let board = Board {
        layers: Arc::new(layers()),
        ..Board::default()
    };
    let body = Shape {
        kind: ShapeKind::Rect {
            a: Point::new(-2_500_000, -5_200_000),
            b: Point::new(7_500_000, 4_600_000),
            radius: 0,
        },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(2),
        net: NetId(0),
        src: None,
    };
    let block = |library: &str, side| Footprint {
        library: library.into(),
        side,
        shapes: vec![body.clone()],
        ..Footprint::default()
    };
    let lying = "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-2_1x02_P5.00mm_Horizontal";
    let found = facing(&board, &block(lying, Side::Top));
    assert_eq!((found.angle, found.opens, found.front), (270.0, true, 4_600_000));
    let below = facing(&board, &block(lying, Side::Bottom));
    assert_eq!((below.angle, below.opens), (90.0, true));
    let standing = "TerminalBlock_Phoenix:TerminalBlock_Phoenix_PTSM-0,5-2-2.5-V-THR_1x02_P2.50mm_Vertical";
    let up = facing(&board, &block(standing, Side::Top));
    assert_eq!((up.angle, up.opens), (270.0, false));
    // Any other part goes by where its body reaches furthest.
    assert_eq!(facing(&board, &block("Connector:Other", Side::Top)).angle, 0.0);
}

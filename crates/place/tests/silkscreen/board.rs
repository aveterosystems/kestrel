//! Boards made up for the tests, and what the design rule checks find on their silkscreen.

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind, Progress};
use ecad_model::*;
use ecad_rules::Rules;

use crate::made::{board, change, put, small};

pub const SILK: LayerId = LayerId(5);
pub const MASK: LayerId = LayerId(6);
pub const FAB: LayerId = LayerId(7);

/// A board of a width and height in millimetres with resistors at places on it, each with its name on its own pads.
pub fn resistors(size: (f64, f64), places: &[(f64, f64)]) -> Board {
    let named = |n: usize| {
        let mut part = small(&format!("R{}", n + 1), 1, 2);
        part.pads.iter_mut().for_each(|pad| pad.layers.insert(MASK));
        part.properties[0].text = Some(Text {
            text: part.properties[0].value.clone(),
            layer: SILK,
            at: Point::ZERO,
            angle: 0.0,
            style: TextStyle {
                size: (mm(1.0), mm(1.0)),
                thickness: Some(mm(0.15)),
                bold: false,
                italic: false,
                mirrored: false,
                h: HAlign::Centre,
                v: VAlign::Middle,
                face: None,
            },
            room: None,
            knockout: false,
            outlines: None,
            visible: true,
            src: None,
        });
        part
    };
    let mut board = board(size, (0..places.len()).map(named).collect());
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Top,
    };
    Arc::make_mut(&mut board.layers).extend([
        layer("F.SilkS", LayerKind::Silk),
        layer("F.Mask", LayerKind::Mask),
        layer("F.Fab", LayerKind::Fab),
    ]);
    for (n, &(x, y)) in places.iter().enumerate() {
        put(&mut board, n, x, y);
    }
    board
}

pub fn rules(board: &Board, settings: &DesignSettings) -> Rules {
    Rules::new(board, settings, crate::boards::draw)
}

pub fn text(board: &Board, part: usize) -> &Text {
    board.footprints[part].properties[0].text.as_ref().unwrap()
}

pub fn change_text(board: &mut Board, part: usize, how: impl FnOnce(&mut Text)) {
    change(board, part, |f| how(f.properties[0].text.as_mut().unwrap()));
}

/// What the design rule checks find about the silkscreen.
pub fn findings(board: &Board, settings: &DesignSettings) -> usize {
    let checked = Checked::new(rules(board, settings), &Progress::default()).unwrap();
    let kinds = [Kind::SilkOverMask, Kind::SilkOverlap, Kind::SilkEdge];
    let is_silk = |kind: Kind| kinds.contains(&kind);
    checked.findings().into_iter().filter(|f| is_silk(f.kind)).count()
}

//! Where the 3D model of a footprint is, and how it is placed.

use ecad_model::Model3d;

use crate::Node;
use crate::notes::Notes;
use crate::values::{first_number, first_text};

pub(super) fn read_model<'a>(node: Node<'a>, notes: &mut Notes<'a>) -> Model3d {
    let mut model = Model3d {
        path: first_text(node),
        visible: true,
        opacity: 1.0,
        offset: [0.0; 3],
        scale: [1.0; 3],
        rotate: [0.0; 3],
    };
    for word in node.args().skip(1) {
        match word.word() {
            b"hide" => model.visible = !word.is_on(),
            b"opacity" => model.opacity = first_number(word).unwrap_or(1.0),
            b"offset" => model.offset = xyz(word, 0.0),
            // Before KiCad 5 this was in inches.
            b"at" => model.offset = xyz(word, 0.0).map(|v| v * 25.4),
            b"scale" => model.scale = xyz(word, 1.0),
            b"rotate" => model.rotate = xyz(word, 0.0),
            _ => notes.unknown(word),
        }
    }
    model
}

fn xyz(node: Node, usual: f64) -> [f64; 3] {
    let values = node.get("xyz");
    [0, 1, 2].map(|n| values.and_then(|v| v.arg(n)?.number()).unwrap_or(usual))
}

//! The pads of a land pattern, each as it is given.

use ecad_model::{PadKind, PadShape};

use super::{Pad, rounded};
use crate::footprint::{DrawnPad, DrawnShape, Package};

/// No package has more.
const MOST: usize = 3000;

pub(super) fn pads(package: &Package, notes: &mut Vec<String>) -> Result<Vec<Pad>, String> {
    if package.pads.len() > MOST {
        return Err(format!("A footprint can have at most {MOST} pads."));
    }
    notes.push(match package.from_below {
        true => "Pads as the land pattern gives them, turned over, as it is drawn from below.".into(),
        false => "Pads as the land pattern gives them.".into(),
    });
    let mut pads = vec![];
    for drawn in &package.pads {
        let number = drawn.number.trim();
        if drawn.at.iter().chain(&drawn.size).any(|figure| !figure.is_finite())
            || !drawn.hole.iter().all(|side| (0. ..100.).contains(side))
        {
            return Err(format!("Pad {number} has a size or place that isn't a number."));
        }
        let has_hole = drawn.hole.iter().all(|side| *side > 0.);
        let is_filled = |axis: usize| drawn.hole[axis] >= drawn.size[axis];
        if has_hole && number.is_empty() && is_filled(0) && is_filled(1) {
            pads.push(hole(package, drawn));
            continue;
        }
        if (0..2).any(|axis| drawn.hole[axis] > drawn.size[axis]) {
            return Err(format!("The hole of pad {number} is larger than the pad."));
        }
        let is_square = drawn.size[0] == drawn.size[1];
        pads.push(Pad {
            kind: if has_hole { PadKind::Through } else { PadKind::Smd },
            hole: has_hole.then_some(drawn.hole),
            shape: match drawn.shape {
                DrawnShape::Rounded => rounded(drawn.size),
                DrawnShape::Square => PadShape::Rect,
                DrawnShape::Round if is_square => PadShape::Circle,
                DrawnShape::Round => PadShape::Oval,
            },
            ..Pad::flat(number, place(package, drawn), drawn.size)
        });
    }
    Ok(pads)
}

/// A hole without copper, as for a locating peg.
fn hole(package: &Package, drawn: &DrawnPad) -> Pad {
    Pad {
        kind: PadKind::Unplated,
        hole: Some(drawn.hole),
        shape: match drawn.hole[0] == drawn.hole[1] {
            true => PadShape::Circle,
            false => PadShape::Oval,
        },
        ..Pad::flat("", place(package, drawn), drawn.hole)
    }
}

/// Where it is from above.
fn place(package: &Package, drawn: &DrawnPad) -> [f64; 2] {
    let [x, y] = drawn.at;
    [if package.from_below { -x } else { x }, y]
}

//! The pads of a land pattern, each as it is given.

use ecad_model::{PadKind, PadShape};

use super::{Pad, rounded};
use crate::footprint::{DrawnShape, Package};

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
        if drawn.at.iter().chain(&drawn.size).any(|figure| !figure.is_finite()) || !(0. ..100.).contains(&drawn.hole) {
            return Err(format!("Pad {number} has a size or place that isn't a number."));
        }
        if drawn.hole > drawn.size[0].min(drawn.size[1]) {
            return Err(format!("The hole of pad {number} is larger than the pad."));
        }
        let x = if package.from_below { -drawn.at[0] } else { drawn.at[0] };
        let is_square = drawn.size[0] == drawn.size[1];
        let has_hole = drawn.hole > 0.;
        pads.push(Pad {
            kind: if has_hole { PadKind::Through } else { PadKind::Smd },
            hole: has_hole.then_some(drawn.hole),
            shape: match drawn.shape {
                DrawnShape::Rounded => rounded(drawn.size),
                DrawnShape::Square => PadShape::Rect,
                DrawnShape::Round if is_square => PadShape::Circle,
                DrawnShape::Round => PadShape::Oval,
            },
            ..Pad::flat(number, [x, drawn.at[1]], drawn.size)
        });
    }
    Ok(pads)
}

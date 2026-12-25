//! Silkscreen over the openings in the solder mask above pads, which the maker cuts off.
//!
//! shortcut: only drawings are checked, not texts on silkscreen, add their strokes from `ecad_rules::shape` once
//! someone puts a text over a pad.

use ecad_model::{Footprint, Layer, LayerKind, Side};
use ecad_rules::shape::{Outline, drawing, pad};

use super::pads::name;
use super::{Finding, Subject};

pub(super) fn check(f: &Footprint, layers: &[Layer]) -> Vec<Finding> {
    let kind_of = |l: ecad_model::LayerId| layers.get(l.0 as usize).map(|l| (l.kind, l.side));
    let mut found = Vec::new();
    for (n, shape) in f.shapes.iter().enumerate() {
        let Some((LayerKind::Silk, side)) = kind_of(shape.layer) else {
            continue;
        };
        let silk = Outline::new(drawing(shape, &f.place));
        for (k, p) in f.pads.iter().enumerate() {
            if !has_mask_on(p, side, &kind_of) {
                continue;
            }
            let opening = Outline::new(pad(p, &f.place, p.mask_margin.unwrap_or(0)));
            if silk.touches(&opening) {
                found.push(Finding {
                    text: format!("Silkscreen runs over pad {}.", name(p)),
                    subjects: vec![Subject::Shape(n), Subject::Pad(k)],
                    at: p.at,
                });
            }
        }
    }
    found
}

fn has_mask_on(
    p: &ecad_model::Pad,
    side: Side,
    kind_of: &impl Fn(ecad_model::LayerId) -> Option<(LayerKind, Side)>,
) -> bool {
    p.layers.iter().any(|l| kind_of(l) == Some((LayerKind::Mask, side)))
}

//! Pads of other numbers that overlap, which would join two pins. Pads with the same number may, as they are one pin.

use ecad_model::{Footprint, Layer, LayerKind, Pad};
use ecad_rules::shape::{Outline, pad};

use super::{Finding, Subject};

pub(super) fn check(f: &Footprint, layers: &[Layer]) -> Vec<Finding> {
    let copper: Vec<_> = f.pads.iter().map(|p| Outline::new(pad(p, &f.place, 0))).collect();
    let mut found = Vec::new();
    for (i, a) in f.pads.iter().enumerate() {
        for (j, b) in f.pads.iter().enumerate().skip(i + 1) {
            let same_pin = !a.number.is_empty() && a.number == b.number;
            if same_pin || !share_copper(a, b, layers) || !copper[i].touches(&copper[j]) {
                continue;
            }
            found.push(Finding {
                text: format!("Pads {} and {} overlap.", name(a), name(b)),
                subjects: vec![Subject::Pad(i), Subject::Pad(j)],
                at: a.at,
            });
        }
    }
    found
}

/// Whether two pads are on a copper layer together.
fn share_copper(a: &Pad, b: &Pad, layers: &[Layer]) -> bool {
    let is_copper = |l: &ecad_model::LayerId| {
        layers
            .get(l.0 as usize)
            .is_some_and(|l| matches!(l.kind, LayerKind::Copper(_)))
    };
    a.layers.iter().filter(is_copper).any(|l| b.layers.contains(l))
}

/// How a pad is called in a sentence: by its number, or as a hole without one.
pub(super) fn name(p: &Pad) -> String {
    if p.number.is_empty() {
        "without a number".to_owned()
    } else {
        p.number.to_string()
    }
}

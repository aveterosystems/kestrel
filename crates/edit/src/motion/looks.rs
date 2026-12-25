//! Pads and vias that differ from layer to layer, when they are turned over.
//!
//! What they are at the front is what holds where nothing else is said, so front and back change places
//! and every layer in between takes along what it was.
//!
//! Ported from `PADSTACK::FlipLayers` in KiCad's `pcbnew/padstack.cpp`, which leaves through vias as they
//! are. Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::mem::swap;

use ecad_model::*;

use super::Sides;

const FRONT: LayerId = LayerId(0);

/// Gives each layer of a pad the look of the opposite one. The looks themselves are mirrored elsewhere.
pub(super) fn swap_looks(p: &mut Pad, sides: &Sides) {
    let sets = p.others.iter_mut().map(|look| &mut look.layers).collect();
    let (back, unnamed) = turn_layers(sets, sides);
    let Some(back) = back else { return };
    let look = &mut p.others[back];
    swap(&mut p.shape, &mut look.shape);
    swap(&mut p.size, &mut look.size);
    swap(&mut p.offset, &mut look.offset);
    let look = look.clone();
    let kept = unnamed.into_iter().map(|layers| PadLook { layers, ..look.clone() });
    p.others.extend(kept);
}

/// The same for the sizes of a via.
pub(super) fn swap_sizes(v: &mut Via, sides: &Sides) {
    let sets = v.others.iter_mut().map(|(layers, _)| layers).collect();
    let (back, unnamed) = turn_layers(sets, sides);
    let Some(back) = back else { return };
    swap(&mut v.size, &mut v.others[back].1);
    let size = v.others[back].1;
    let kept = unnamed.into_iter().map(|layers| (layers, size));
    v.others.extend(kept);
}

/// What is drilled and cut out of the hole of a pad or via comes from the other side then.
pub(super) fn turn_machining_over(machining: &mut Option<Box<Machining>>, sides: &Sides) {
    if let Some(m) = machining {
        **m = m.turned_over(|l| sides.opposite(l));
    }
}

/// Turns over the layers that differ from the front. Also gives which of them holds for the back, and the
/// inner layers of which nothing was said, so that they were like the front.
fn turn_layers(others: Vec<&mut LayerSet>, sides: &Sides) -> (Option<usize>, Vec<LayerSet>) {
    let back = sides.opposite(FRONT);
    let place = others.iter().position(|layers| layers.contains(back));
    let mut named = LayerSet::default();
    for (n, layers) in others.into_iter().enumerate() {
        if Some(n) != place {
            *layers = layers.iter().map(|l| sides.opposite(l)).collect();
        }
        named.0 |= layers.0;
    }
    let inner = (FRONT.0 + 1..back.0).map(LayerId);
    let unnamed = inner.filter(|&l| !named.contains(l));
    (place, unnamed.map(|l| [l].into_iter().collect()).collect())
}

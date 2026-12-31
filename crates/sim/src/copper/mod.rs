//! Turning the board's items into plain copper outlines, one joined set per net and layer.
//!
//! - `items` draws the copper of tracks, vias, shapes and pads, with the lines of `strokes` and the
//!   circles and corners of `curves`.
//! - `joining` makes one outline of those that overlap.

mod curves;
mod items;
mod joining;
mod strokes;
#[cfg(test)]
mod tests;

use ecad_model::{Board, LayerId, Machining, NetId, PadKind, Point};
use i_overlay::core::fill_rule::FillRule;

pub(crate) use curves::{bezier, circle, rounded_box};
pub(crate) use items::{pad, pad_centre, shape, via_pad};
pub(crate) use joining::{area, combined, doubled_area, join, pieces};
#[cfg(test)]
pub(crate) use strokes::capsule;

use items::track;

/// Closed outlines, outside anticlockwise and holes clockwise (or both the other way round).
pub(crate) type Outlines = Vec<Vec<Point>>;

/// All copper on a layer, joined. `net` limits it to one net; without it every net counts.
pub(crate) fn on_layer(board: &Board, layer: LayerId, net: Option<NetId>) -> Outlines {
    let ours = |n: NetId| net.is_none_or(|want| want == n);
    let mut rings = Outlines::new();
    for t in board.tracks.iter().filter(|t| t.layer == layer && ours(t.net)) {
        track(t, &mut rings);
    }
    let is_left = |m: &Option<Box<Machining>>| board.milled(m.as_deref(), layer).is_none();
    let vias = board.vias.iter().filter(|v| v.pads.contains(layer) && ours(v.net));
    for v in vias.filter(|v| is_left(&v.machining)) {
        rings.push(via_pad(v, layer));
    }
    let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    for z in zones.filter(|z| z.keepout.is_none() && ours(z.net)) {
        rings.extend(z.fills.iter().filter(|f| f.layer == layer).map(|f| f.outline.clone()));
    }
    for s in board.shapes.iter().filter(|s| s.layer == layer && ours(s.net)) {
        shape(s, &mut rings);
    }
    for fp in board.footprints.iter() {
        for s in fp.shapes.iter().filter(|s| s.layer == layer && ours(s.net)) {
            let start = rings.len();
            shape(s, &mut rings);
            rings[start..]
                .iter_mut()
                .flatten()
                .for_each(|p| *p = fp.place.apply(*p));
        }
        for p in &fp.pads {
            if p.layers.contains(layer) && p.kind != PadKind::Unplated && ours(p.net) && is_left(&p.machining) {
                pad(fp, &p.on(layer), &mut rings);
            }
        }
    }
    join(&rings, FillRule::NonZero)
}

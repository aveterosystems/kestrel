//! Whether two footprints have the same pads.

use ecad_model::{LayerSet, Pad, PadDetails, PadShape, Shape, UnusedRings};

use super::alike::Leeway;
use super::pairs::{are_close, pair_up};
use super::shapes::is_same_kind;

/// A pad with all that is known of it.
pub(super) struct Described<'a> {
    pub pad: &'a Pad,
    pub number: &'a str,
    pub details: PadDetails,
    /// Relative to the footprint.
    pub angle: f64,
}

/// Only pads that lose their unused rings may lack layers.
pub(super) fn are_alike(own: &[Described], library: &[Described], leeway: Leeway) -> bool {
    pair_up(own, library, |a, b| {
        let may_lack = match a.details.unused_rings {
            UnusedRings::Keep => LayerSet::default(),
            UnusedRings::Remove | UnusedRings::KeepEnds => leeway.may_lack,
        };
        a.number == b.number
            && are_close(a.pad.at, b.pad.at)
            && are_close(a.pad.offset, b.pad.offset)
            && (a.pad.kind, a.pad.size, a.pad.drill) == (b.pad.kind, b.pad.size, b.pad.drill)
            && is_same_angle(a.angle, b.angle)
            && Leeway { may_lack, ..leeway }.covers(a.pad.layers, b.pad.layers)
            && has_same_details(&a.details, &b.details)
            && is_same_shape(&a.pad.shape, &b.pad.shape)
    })
}

/// How far two shares or angles may be apart.
const CLOSE: f64 = 0.000_01;

fn is_same_angle(a: f64, b: f64) -> bool {
    let apart = (a - b).rem_euclid(360.0);
    apart.min(360.0 - apart) <= CLOSE
}

fn has_same_details(a: &PadDetails, b: &PadDetails) -> bool {
    (a.die_length, a.used_as, a.unused_rings) == (b.die_length, b.used_as, b.unused_rings)
}

fn is_same_shape(a: &PadShape, b: &PadShape) -> bool {
    let is_close = |a: &f64, b: &f64| (a - b).abs() <= CLOSE;
    match (a, b) {
        (PadShape::RoundRect { ratio: a }, PadShape::RoundRect { ratio: b }) => is_close(a, b),
        (
            PadShape::Chamfered { ratio, round, corners },
            PadShape::Chamfered {
                ratio: other_ratio,
                round: other_round,
                corners: other_corners,
            },
        ) => is_close(ratio, other_ratio) && is_close(round, other_round) && corners == other_corners,
        (PadShape::Custom { rect: a, parts: own }, PadShape::Custom { rect: b, parts: other }) => {
            // Here the order counts, and so does the pen.
            let is_same_part = |(a, b): (&Shape, &Shape)| {
                is_same_kind(&a.kind, &b.kind) && (a.width, a.style, a.fill) == (b.width, b.style, b.fill)
            };
            a == b && own.len() == other.len() && own.iter().zip(other).all(is_same_part)
        }
        _ => a == b,
    }
}

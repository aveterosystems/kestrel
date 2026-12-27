//! What tells pin 1, or the end that matters, on the silkscreen.

use super::{
    drawing::{Edges, Line, SILK, SILK_TO_BODY, kept_clear},
    pads::Pad,
};

/// Half the width of the mark of pin 1, and how high it is.
const HALF: f64 = 0.18;
const HIGH: f64 = 0.25;

/// Lines round the end that matters, open towards the other: how KiCad's libraries mark cathodes and plus.
pub(super) fn bracket(body: Edges, first: &Pad) -> Vec<Line> {
    let clear = kept_clear(first);
    let x = clear[0].min(body[0] - SILK_TO_BODY);
    let y = clear[3].max(body[3] + SILK_TO_BODY);
    let end = -first.at[0];
    vec![[[end, -y], [x, -y]], [[x, -y], [x, y]], [[x, y], [end, y]]]
}

/// A small triangle that points at pad 1, beside the body and clear of every pad. It stands where it is nearest to the
/// pad and reaches least out of the courtyard.
pub(super) fn triangle(body: Edges, courtyard: Edges, first: &Pad, pads: &[Pad]) -> Option<[[f64; 2]; 3]> {
    let room = SILK_TO_BODY + SILK + SILK / 2.;
    let lines = [body[0] - room, body[1] - room, body[2] + room, body[3] + room];
    let taken: Vec<Edges> = pads.iter().map(kept_clear).chain([lines]).collect();
    let own = kept_clear(first);
    let mut best: Option<(f64, [[f64; 2]; 3])> = None;
    // Above, left, below and right of the pad, next to it or else beside the body.
    for (axis, sign) in [(1, -1.), (0, -1.), (1, 1.), (0, 1.)] {
        let edge = |of: &Edges| if sign < 0. { of[axis] } else { of[axis + 2] };
        let near = edge(&own);
        let far = if sign < 0. {
            near.min(edge(&lines))
        } else {
            near.max(edge(&lines))
        };
        for tip in [near, far] {
            let mark = pointing(first.at, axis, tip, sign);
            let edges = around(&mark);
            if taken.iter().any(|taken| overlap(edges, *taken)) {
                continue;
            }
            let cost = (tip - near).abs() + sticks_out(edges, courtyard);
            if best.is_none_or(|(least, _)| cost < least - 1e-9) {
                best = Some((cost, mark));
            }
        }
    }
    best.map(|(_, mark)| mark)
}

/// A triangle with its tip at `tip` along an axis, that opens away from the pad.
fn pointing(pad: [f64; 2], axis: usize, tip: f64, sign: f64) -> [[f64; 2]; 3] {
    [(0., 0.), (HIGH, HALF), (HIGH, -HALF)].map(|(out, along)| {
        let mut at = pad;
        at[axis] = tip + sign * out;
        at[1 - axis] += along;
        at
    })
}

fn around(points: &[[f64; 2]; 3]) -> Edges {
    let of = |axis: usize, pick: fn(f64, f64) -> f64| points.iter().map(|at| at[axis]).reduce(pick).unwrap_or(0.);
    [of(0, f64::min), of(1, f64::min), of(0, f64::max), of(1, f64::max)]
}

/// Whether two boxes share more than an edge.
fn overlap(a: Edges, b: Edges) -> bool {
    const SAME: f64 = 1e-6;
    (0..2).all(|axis| a[axis] < b[axis + 2] - SAME && b[axis] < a[axis + 2] - SAME)
}

/// How far a box with its line is out of another at the worst side.
fn sticks_out(edges: Edges, of: Edges) -> f64 {
    let sides = (0..2).flat_map(|axis| [of[axis] - edges[axis], edges[axis + 2] - of[axis + 2]]);
    sides.fold(0., |most, side| f64::max(most, side + SILK / 2.))
}

//! Copper drawn as rows of tracks.

use crate::*;

/// A track through some places, in millimetres.
pub(super) fn path(b: &mut Board, layer: LayerId, wide: f64, places: &[[f64; 2]]) {
    for ends in places.windows(2) {
        let [from, to] = [ends[0], ends[1]].map(|[x, y]| Point::mm(x, y));
        track(b, A, layer, wide, from, to);
    }
}

/// Places so far apart, evenly about a middle.
pub(super) fn row(count: usize, apart: f64, middle: f64) -> impl Iterator<Item = f64> {
    (0..count).map(move |i| middle + apart * (i as f64 - (count - 1) as f64 / 2.0))
}

//! Telling apart the pieces of copper that share a square, and where each meets the square's sides.

use ecad_model::Point;
use i_overlay::core::fill_rule::FillRule;

use super::{Clip, Square, Xy};
use crate::copper::{self, Outlines};

/// Where copper meets each side of a square: 0 left, 1 right, 2 top, 3 bottom. Places along the
/// side are in units of the square.
pub(super) type Openings = [Vec<(f64, f64)>; 4];

pub(super) fn openings(clip: Option<&Clip>, s: Square) -> Openings {
    let Some(clip) = clip else {
        return std::array::from_fn(|_| vec![(0.0, 1.0)]);
    };
    let mut runs: [Vec<(f64, i32)>; 4] = Default::default();
    let hi = [s.min[0] + s.side, s.min[1] + s.side];
    for (a, b) in clip.edges() {
        for axis in 0..2 {
            for (end, line) in [s.min[axis], hi[axis]].into_iter().enumerate() {
                if a[axis] == line && b[axis] == line {
                    let along = |p: Xy| s.local(p)[1 - axis];
                    runs[axis * 2 + end].extend([(along(a), 1), (along(b), -1)]);
                }
            }
        }
    }
    runs.map(|mut run| {
        run.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let (mut out, mut depth, mut from) = (Vec::new(), 0, 0.0);
        for (t, d) in run {
            if depth == 0 {
                from = t;
            }
            depth += d;
            if depth == 0 && t - from > 1e-9 {
                out.push((from, t));
            }
        }
        out
    })
}

/// Splits a square's copper into the pieces that do not touch inside it.
pub(super) fn pieces(clip: Clip, s: Square) -> Vec<Clip> {
    // Whole numbers fine enough that rounding is far below any real dimension.
    let grid = (1u64 << 40) as f64;
    let to = |p: &Xy| {
        let l = s.local(*p);
        Point::new((l[0] * grid).round() as i64, (l[1] * grid).round() as i64)
    };
    let hi = [s.min[0] + s.side, s.min[1] + s.side];
    let back = |p: Point| {
        let one = |v: i64, k: usize| match v {
            0 => s.min[k],
            v if v == grid as i64 => hi[k],
            v => s.min[k] + v as f64 / grid * s.side,
        };
        [one(p.x, 0), one(p.y, 1)]
    };
    let rings: Outlines = clip.rings().map(|r| r.iter().map(to).collect()).collect();
    let joined = copper::pieces(&rings, FillRule::NonZero);
    let one = |piece: Outlines| {
        let mut out = Clip::default();
        for ring in piece {
            out.points.extend(ring.into_iter().map(back));
            out.ends.push(out.points.len() as u32);
        }
        out
    };
    if joined.is_empty() {
        vec![clip]
    } else {
        joined.into_iter().map(one).collect()
    }
}

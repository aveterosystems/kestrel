//! Runs of things that sit close together.

use std::ops::Range;

use crate::{
    flat::prims::{LINE, Prim},
    mesh::{self, Local},
};

/// A run of prims or triangle corners that sit close together, so a frame can skip what is out of view.
#[derive(Clone, Debug)]
pub(crate) struct Chunk {
    pub min: Local,
    pub max: Local,
    pub run: Range<u32>,
    /// The largest fading size in it. Zero if anything in it never fades.
    pub size: f32,
}

pub(super) fn chunk(
    all: impl Iterator<Item = ([Local; 2], f32)>,
    first: u32,
    size: usize,
    step: u32,
    out: &mut Vec<Chunk>,
) -> Range<usize> {
    let from = out.len();
    for (i, (r, feature)) in all.enumerate() {
        let i = first + i as u32 * step;
        if ((i - first) / step).is_multiple_of(size as u32) {
            out.push(Chunk {
                min: r[0],
                max: r[1],
                run: i..i,
                size: feature,
            });
        }
        if let Some(c) = out.last_mut() {
            c.min = [c.min[0].min(r[0][0]), c.min[1].min(r[0][1])];
            c.max = [c.max[0].max(r[1][0]), c.max[1].max(r[1][1])];
            c.run.end = i + step;
            c.size = if c.size == 0.0 || feature == 0.0 {
                0.0
            } else {
                c.size.max(feature)
            };
        }
    }
    from..out.len()
}

/// The size a prim fades away at, or zero when it never does.
pub(super) fn fading(p: &Prim) -> f32 {
    if p.bits & 3 == LINE { p.e } else { 0.0 }
}

/// Puts neighbours next to each other: the bits of x and y, interleaved.
pub(super) fn nearby([x, y]: Local) -> u64 {
    let spread = |v: i32| {
        let mut v = (v as i64 + mesh::REACH) as u64 >> 4;
        for (by, mask) in [
            (16, 0x0000_ffff_0000_ffff),
            (8, 0x00ff_00ff_00ff_00ff),
            (4, 0x0f0f_0f0f_0f0f_0f0f),
            (2, 0x3333_3333_3333_3333),
            (1, 0x5555_5555_5555_5555),
        ] {
            v = (v | v << by) & mask;
        }
        v
    };
    spread(x) | spread(y) << 1
}

/// The middle of a box.
pub(super) fn middle([min, max]: [Local; 2]) -> Local {
    [0, 1].map(|i| ((min[i] as i64 + max[i] as i64) / 2) as i32)
}

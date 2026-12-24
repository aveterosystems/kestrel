//! The laminate between the copper layers, cut into slabs with a plane of values in each.

use crate::stack::Stack;

/// Laminate thicker than this gets more than one plane, in metres.
pub(super) const SLICE: f64 = 0.25e-3;

/// A plane of laminate, halfway through a slab.
#[derive(Clone, Copy)]
pub(super) struct Plane {
    /// Metres from it to either face of its slab.
    pub half: f64,
    /// Metres down, as in [`crate::stack::CopperLayer`].
    pub depth: f64,
}

/// Laminate planes from top to bottom, and those next to each copper layer.
pub(super) struct Planes {
    pub all: Vec<Plane>,
    pub above: Vec<Option<usize>>,
    pub below: Vec<Option<usize>>,
}

impl Planes {
    /// Slabs of laminate no thicker than `slice` metres.
    pub(super) fn new(stack: &Stack, slice: f64) -> Self {
        let mut out = Self {
            all: vec![],
            above: vec![],
            below: vec![],
        };
        let slab = |all: &mut Vec<Plane>, top: f64, thickness: f64| {
            let n = (thickness / slice).ceil() as usize;
            let half = thickness / n as f64 / 2.0;
            let depth = |i: usize| top + (2 * i + 1) as f64 * half;
            all.extend((0..n).map(|i| Plane { half, depth: depth(i) }));
        };
        let first = stack.copper.first().map_or(0.0, |c| c.depth - c.thickness / 2.0);
        slab(&mut out.all, first - stack.bare[0], stack.bare[0]);
        for (l, c) in stack.copper.iter().enumerate() {
            out.above.push(out.all.len().checked_sub(1));
            let from = out.all.len();
            let thickness = stack.gaps.get(l).copied().unwrap_or(stack.bare[1]);
            slab(&mut out.all, c.depth + c.thickness / 2.0, thickness);
            out.below.push((out.all.len() > from).then_some(from));
        }
        out
    }
}

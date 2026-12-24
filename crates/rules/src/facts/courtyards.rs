//! The space a footprint keeps for itself, on the top and on the bottom.
//!
//! Ported from `FOOTPRINT::BuildCourtyardCaches` in KiCad's `pcbnew/footprint.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerKind, Nm, Shape, Side};

use crate::shape::{self, Area, Core, Outline, Part, RingFault, RingFaultKind};

/// How far the ends of two lines may be apart and still be joined.
const GAP: Nm = 20_000;
/// Courtyards are this much smaller than drawn, so that they may touch.
const INSET: Nm = 5_000;

#[derive(Clone, Debug, Default)]
pub struct Courtyards {
    pub top: Option<Outline>,
    pub bottom: Option<Outline>,
    /// Where the drawings do not close, with places in the footprint's list of shapes.
    pub faults: Vec<RingFault>,
}

impl Courtyards {
    pub(crate) fn new(f: &Footprint, board: &Board) -> Self {
        let mut faults = Vec::new();
        let mut side = |side: Side| {
            let is_courtyard = |s: &Shape| {
                let layer = board.layers.get(s.layer.0 as usize);
                layer.is_some_and(|l| l.kind == LayerKind::Courtyard && l.side == side)
            };
            let drawn = f.shapes.iter().enumerate().filter(|(_, s)| is_courtyard(s));
            let (places, shapes): (Vec<usize>, Vec<_>) = drawn.map(|(n, s)| (n, (s, f.place))).unzip();
            let rings = shape::close(&shapes, GAP);
            let is_open = rings.faults.iter().any(|fault| fault.kind == RingFaultKind::Open);
            faults.extend(rings.faults.iter().map(|fault| RingFault {
                shapes: (places[fault.shapes.0], places[fault.shapes.1]),
                ..*fault
            }));
            let area = || Area::new(rings.rings.clone()).shrunk(INSET);
            let is_there = !is_open && !rings.rings.is_empty();
            is_there.then(|| Outline::new(vec![Part::new(Core::Area(Arc::new(area())), 0.0)]))
        };
        let (top, bottom) = (side(Side::Top), side(Side::Bottom));
        Self { top, bottom, faults }
    }

    pub fn is_empty(&self) -> bool {
        self.top.is_none() && self.bottom.is_none()
    }

    /// `None` for a side without one, and for inner layers.
    pub fn on(&self, side: Side) -> Option<&Outline> {
        match side {
            Side::Top => self.top.as_ref(),
            Side::Bottom => self.bottom.as_ref(),
            Side::Inner => None,
        }
    }
}

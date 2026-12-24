//! Rule areas and zones, as conditions ask about them.

use std::sync::Arc;

use ecad_model::{Board, Zone};

use crate::shape::{Area, Core, Outline, Part};

/// Two things that far apart still count as touching, and closer ones as apart. This is
/// `m_DRCEpsilon` of KiCad.
pub(crate) const TOLERANCE: ecad_model::Nm = 500;

pub(crate) struct AreaFacts {
    pub zone: Arc<Zone>,
    /// The place in the board of the footprint it is a part of.
    pub footprint: Option<usize>,
    pub outline: Arc<Area>,
    /// A little smaller, so that what only touches the area is outside.
    pub shrunk: Outline,
}

pub(super) fn all(board: &Board) -> Vec<AreaFacts> {
    let own = board.zones.iter().map(|z| (z, None));
    let footprints = board.footprints.iter().enumerate();
    let theirs = footprints.flat_map(|(n, f)| f.zones.iter().map(move |z| (z, Some(n))));
    let facts = |(zone, footprint): (&Arc<Zone>, Option<usize>)| {
        let outline = Area::new(zone.outline.clone());
        let shrunk = Part::new(Core::Area(Arc::new(outline.shrunk(TOLERANCE))), 0.0);
        AreaFacts {
            zone: zone.clone(),
            footprint,
            outline: Arc::new(outline),
            shrunk: Outline::new(vec![shrunk]),
        }
    };
    own.chain(theirs).filter(|(z, _)| !z.teardrop).map(facts).collect()
}

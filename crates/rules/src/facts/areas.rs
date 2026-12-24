//! Rule areas and zones, as conditions ask about them.

use std::sync::Arc;

use ecad_model::{Board, Zone};

use crate::ItemId;
use crate::shape::{Area, Core, Outline, Part};

/// Two things that far apart still count as touching, and closer ones as apart. This is
/// `m_DRCEpsilon` of KiCad.
pub(crate) const TOLERANCE: ecad_model::Nm = 500;

pub(crate) struct AreaFacts {
    pub zone: Arc<Zone>,
    pub id: ItemId,
    pub outline: Arc<Area>,
    /// A little smaller, so that what only touches the area is outside.
    pub shrunk: Outline,
}

pub(super) fn all(board: &Board) -> Vec<AreaFacts> {
    let own = (0..).zip(board.zones.iter()).map(|(n, z)| (ItemId::Zone(n), z));
    let theirs = (0..).zip(board.footprints.iter()).flat_map(|(f, footprint)| {
        let zones = (0..).zip(&footprint.zones);
        zones.map(move |(n, z)| (ItemId::FootprintZone(f, n), z))
    });
    let facts = |(id, zone): (ItemId, &Arc<Zone>)| {
        let outline = Area::new(zone.outline.clone());
        let shrunk = Part::new(Core::Area(Arc::new(outline.shrunk(TOLERANCE))), 0.0);
        AreaFacts {
            zone: zone.clone(),
            id,
            outline: Arc::new(outline),
            shrunk: Outline::new(vec![shrunk]),
        }
    };
    own.chain(theirs).filter(|(_, z)| !z.teardrop).map(facts).collect()
}

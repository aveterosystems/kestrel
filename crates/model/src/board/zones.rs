//! Filled areas of copper, and areas that forbid things.

use std::sync::Arc;

use crate::{LayerId, LayerSet, NetId, Nm, Point, Polygon, Pour, Source};

/// An area to fill with copper, or a rule area.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub name: Option<Arc<str>>,
    pub net: NetId,
    pub layers: LayerSet,
    pub outline: Polygon,
    /// Copper as the file last filled it. Each piece has no holes: cuts join them to the outside.
    pub fills: Vec<ZoneFill>,
    pub priority: u32,
    pub clearance: Nm,
    pub min_width: Nm,
    pub join: PadJoin,
    pub spoke_gap: Nm,
    pub spoke_width: Nm,
    pub pour: Pour,
    /// `Some` makes this a rule area with no copper of its own.
    pub keepout: Option<Keepout>,
    pub teardrop: bool,
    pub locked: bool,
    /// Between two areas of the same priority the one with the greater uuid is filled first. 0 when it has none.
    pub uuid: u128,
    pub src: Source,
}

/// One piece of filled copper.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneFill {
    pub layer: LayerId,
    pub outline: Vec<Point>,
    /// Joined to nothing.
    pub island: bool,
}

/// How a filled area joins the pads of its net.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadJoin {
    #[default]
    Spokes,
    Solid,
    None,
    /// Spokes on through-hole pads, solid on the rest.
    SpokesOnHoles,
}

/// What a rule area forbids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keepout {
    pub tracks: bool,
    pub vias: bool,
    pub pads: bool,
    pub copper: bool,
    pub footprints: bool,
}

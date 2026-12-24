//! Tracks and vias.

use crate::{Arc3, LayerId, LayerSet, NetId, Nm, Point, Source};

/// The middle line of a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackShape {
    Line { start: Point, end: Point },
    Arc(Arc3),
}

/// A strip of copper on one layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    pub shape: TrackShape,
    pub width: Nm,
    pub layer: LayerId,
    pub net: NetId,
    pub locked: bool,
    pub src: Source,
}

/// How a via is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViaKind {
    Through,
    /// From one outer layer to an inner one, or between inner layers.
    Blind,
    Buried,
    Micro,
}

/// A plated hole that joins copper layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Via {
    pub at: Point,
    pub size: Nm,
    pub drill: Nm,
    pub kind: ViaKind,
    /// The two copper layers it runs between, upper first.
    pub span: (LayerId, LayerId),
    /// Layers where it has a pad. Without unused pads this is less than its span.
    pub pads: LayerSet,
    pub net: NetId,
    pub locked: bool,
    pub src: Source,
}

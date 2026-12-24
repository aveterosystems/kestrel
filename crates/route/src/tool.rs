//! What is being laid: a track of some width, or a via.

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, Track, TrackShape, Via, ViaKind};

use crate::world::World;

/// A track to be laid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pen {
    pub net: NetId,
    pub width: Nm,
    pub layer: LayerId,
}

impl Pen {
    pub fn track(&self, shape: TrackShape) -> Track {
        Track {
            shape,
            width: self.width,
            layer: self.layer,
            net: self.net,
            locked: false,
            src: None,
        }
    }

    pub fn leg(&self, start: Point, end: Point) -> Track {
        self.track(TrackShape::Line { start, end })
    }
}

/// A via to be laid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Drill {
    pub net: NetId,
    pub size: Nm,
    pub hole: Nm,
    pub kind: ViaKind,
    pub span: (LayerId, LayerId),
}

impl Drill {
    pub fn via(&self, at: Point) -> Via {
        Via {
            at,
            size: self.size,
            drill: self.hole,
            kind: self.kind,
            span: self.span,
            pads: (self.span.0.0..=self.span.1.0).map(LayerId).collect(),
            net: self.net,
            locked: false,
            src: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    Track(Pen),
    Via(Drill),
}

impl Tool {
    pub fn net(&self) -> NetId {
        match self {
            Self::Track(pen) => pen.net,
            Self::Via(drill) => drill.net,
        }
    }

    /// Half as wide as the copper it leaves.
    pub fn half(&self) -> Nm {
        match self {
            Self::Track(pen) => half_up(pen.width),
            Self::Via(drill) => half_up(drill.size),
        }
    }

    pub fn layers(&self, world: &World) -> LayerSet {
        let all: LayerSet = match self {
            Self::Track(pen) => std::iter::once(pen.layer).collect(),
            Self::Via(drill) => (drill.span.0.0..=drill.span.1.0).map(LayerId).collect(),
        };
        LayerSet(all.0 & world.copper().0)
    }
}

/// Half a length, rounded up so that copper is never taken for narrower than it is.
pub(crate) fn half_up(length: Nm) -> Nm {
    (length + 1) / 2
}

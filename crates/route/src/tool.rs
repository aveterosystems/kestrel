//! What is being laid: a track of some width, or a via.

use ecad_model::{Cover, LayerId, LayerSet, NetId, Nm, Point, Track, TrackShape, Via, ViaKind};

use crate::world::World;

/// A track to be laid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// How wide its rings are, or the hole that machining leaves of them.
    pub size: Nm,
    pub hole: Nm,
    pub kind: ViaKind,
    pub span: (LayerId, LayerId),
    /// The layers that this is about. One that is not the same on all of them takes a drill for each look.
    pub on: LayerSet,
    /// Whether machining takes its rings away there, so that no track of its net may lead to it either.
    pub is_cut: bool,
    /// What closes its hole: what the board gives a new via of its kind, or what a moved one had.
    pub cover: Cover,
}

impl Drill {
    pub fn via(&self, at: Point) -> Via {
        Via {
            at,
            size: self.size,
            drill: self.hole,
            kind: self.kind,
            span: self.span,
            pads: self.on,
            net: self.net,
            cover: self.cover,
            ..Via::default()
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
            Self::Via(drill) => drill.on,
        };
        LayerSet(all.0 & world.copper().0)
    }
}

/// Half a length, rounded up so that copper is never taken for narrower than it is.
pub(crate) fn half_up(length: Nm) -> Nm {
    (length + 1) / 2
}

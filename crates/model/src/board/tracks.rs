//! Tracks and vias.

use crate::{Arc3, Cover, LayerId, LayerSet, Machining, NetId, Nm, Point, Source, Teardrop};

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViaKind {
    #[default]
    Through,
    /// From one outer layer to an inner one, or between inner layers.
    Blind,
    Buried,
    Micro,
}

/// A plated hole that joins copper layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Via {
    pub at: Point,
    /// How wide its pads are.
    pub size: Nm,
    /// Layers where they have another width. Usually none.
    pub others: Vec<(LayerSet, Nm)>,
    pub drill: Nm,
    pub machining: Option<Box<Machining>>,
    pub kind: ViaKind,
    /// The two copper layers it runs between, upper first.
    pub span: (LayerId, LayerId),
    /// Layers where it has a pad. Without unused pads this is less than its span.
    pub pads: LayerSet,
    pub net: NetId,
    /// Whether it keeps its net whatever it touches, as vias that stitch zones together do.
    pub free: bool,
    pub cover: Cover,
    pub teardrop: Teardrop,
    pub locked: bool,
    pub src: Source,
}

impl Via {
    /// How wide its pad on one layer is.
    pub fn size_on(&self, layer: LayerId) -> Nm {
        let other = self.others.iter().find(|(layers, _)| layers.contains(layer));
        other.map_or(self.size, |&(_, size)| size)
    }

    /// The width of its widest pad.
    pub fn widest(&self) -> Nm {
        self.others.iter().fold(self.size, |most, &(_, size)| most.max(size))
    }

    /// The layers it runs through in groups of one width, with that width. It need not have a pad on all, and
    /// those where it never has one are left out.
    pub fn sizes(&self) -> impl Iterator<Item = (LayerSet, Nm)> + '_ {
        let span: LayerSet = (self.span.0.0..=self.span.1.0).map(LayerId).collect();
        let special = self.others.iter().fold(0, |all, (layers, _)| all | layers.0);
        std::iter::once((LayerSet(!special), self.size))
            .chain(self.others.iter().copied().filter(|&(_, size)| size > 0))
            .map(move |(layers, size)| (LayerSet(layers.0 & span.0), size))
            .filter(|(layers, _)| layers.0 != 0)
    }
}

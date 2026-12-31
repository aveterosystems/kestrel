//! What a cross-section holds: tracks, and the copper their current comes back through.

use ecad_model::{LayerId, Nm};

/// A kilometre, which is further out than any section reaches.
const FAR: Nm = 1_000_000_000_000;

/// Copper on one layer, from left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Strip {
    pub layer: LayerId,
    pub left: Nm,
    pub right: Nm,
}

impl Strip {
    /// Copper without an end on either side.
    pub fn plane(layer: LayerId) -> Self {
        Self {
            layer,
            left: -FAR,
            right: FAR,
        }
    }
}

/// A cut across some tracks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Section {
    /// Each carries its own signal.
    pub tracks: Vec<Strip>,
    /// Copper at no voltage: planes, or areas beside and under the tracks.
    pub returns: Vec<Strip>,
    /// Copper of no net, such as an area joined to nothing. It carries no charge in all, so its voltage is what the
    /// field around it makes it.
    pub floating: Vec<Strip>,
    /// Whether solder mask covers the copper on the outer layers.
    pub masked: bool,
}

/// How the tracks of a line lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    Single,
    /// A differential pair, side by side.
    Pair {
        gap: Nm,
    },
    /// A differential pair, one track over the other.
    Broadside {
        other: LayerId,
    },
    /// Neighbours that carry signals of their own, for crosstalk.
    Row {
        tracks: usize,
        gap: Nm,
    },
}

/// A line as a designer describes it. Widths are those at the foot of the etched track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub layer: LayerId,
    pub width: Nm,
    pub arrangement: Arrangement,
    /// Layers that hold an unbroken plane. The nearest on each side counts.
    pub planes: Vec<LayerId>,
    /// The gap to ground copper on both sides, on the same layer.
    pub beside: Option<Nm>,
    pub masked: bool,
}

impl Line {
    /// One track with solder mask where the board has it, and no ground copper beside it.
    pub fn single(layer: LayerId, width: Nm, planes: &[LayerId]) -> Self {
        Self {
            layer,
            width,
            arrangement: Arrangement::Single,
            planes: planes.to_vec(),
            beside: None,
            masked: true,
        }
    }

    /// Two tracks side by side, driven against each other.
    pub fn pair(layer: LayerId, width: Nm, gap: Nm, planes: &[LayerId]) -> Self {
        Self {
            arrangement: Arrangement::Pair { gap },
            ..Self::single(layer, width, planes)
        }
    }

    /// The same as plain strips of copper.
    pub fn section(&self) -> Section {
        let (count, gap) = match self.arrangement {
            Arrangement::Single | Arrangement::Broadside { .. } => (1, 0),
            Arrangement::Pair { gap } => (2, gap),
            Arrangement::Row { tracks, gap } => (tracks, gap),
        };
        let at = |i: usize| {
            let left = i as Nm * (self.width + gap);
            Strip {
                layer: self.layer,
                left,
                right: left + self.width,
            }
        };
        let mut tracks: Vec<Strip> = (0..count).map(at).collect();
        let mut layers = vec![self.layer];
        if let Arrangement::Broadside { other } = self.arrangement {
            tracks.push(Strip { layer: other, ..at(0) });
            layers.push(other);
        }
        let mut returns: Vec<Strip> = self.planes.iter().map(|&l| Strip::plane(l)).collect();
        if let (Some(space), Some(last)) = (self.beside, tracks.iter().map(|t| t.right).max()) {
            for layer in layers {
                let whole = Strip::plane(layer);
                returns.push(Strip { right: -space, ..whole });
                returns.push(Strip {
                    left: last + space,
                    ..whole
                });
            }
        }
        Section {
            tracks,
            returns,
            floating: vec![],
            masked: self.masked,
        }
    }
}

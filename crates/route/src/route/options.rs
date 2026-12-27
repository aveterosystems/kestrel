//! What the user has chosen for a route.

use ecad_model::{Grid, LayerId, Nm};

use crate::shape::Corners;

/// What to do about things in the way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Go through them, and say what is too close.
    Mark,
    /// Go as far as there is room.
    Stop,
    #[default]
    WalkAround,
    /// Push tracks and vias of other nets aside, and stop where they cannot be.
    Push,
}

impl Mode {
    /// Whether the way itself takes no notice of what is in it: it is marked or pushed aside afterwards.
    pub(crate) fn goes_through(self) -> bool {
        matches!(self, Self::Mark | Self::Push)
    }
}

/// How far a via goes when the layer changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Through {
    /// From the top to the bottom.
    #[default]
    All,
    /// Between the two layers alone, which makes it blind or buried. Where the stack has no such span, the shortest
    /// of those that join the two.
    Between,
    /// The same, made with a laser where the stack has such a span.
    Micro,
}

/// What the user has chosen for a route.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The layer to start on. A pad that is not there takes the route to its own.
    pub layer: LayerId,
    pub mode: Mode,
    pub corners: Corners,
    /// `None` takes what the rules prefer.
    pub width: Option<Nm>,
    /// Between the halves of a pair, edge to edge. `None` takes what the rules prefer.
    pub gap: Option<Nm>,
    /// Size and hole. `None` takes what the rules prefer.
    pub via: Option<(Nm, Nm)>,
    /// How far from a thing the pointer may be and still mean it, which depends on the zoom.
    pub reach: Nm,
    /// The head ends on this grid where there is nothing to end on.
    pub grid: Grid,
    /// Whether an old track goes when the new one makes it needless.
    pub removes_loops: bool,
}

impl Options {
    /// The usual choices, on a layer.
    pub fn on(layer: LayerId) -> Self {
        Self {
            layer,
            mode: Mode::default(),
            corners: Corners::default(),
            width: None,
            gap: None,
            via: None,
            reach: 0,
            grid: Grid::default(),
            removes_loops: true,
        }
    }
}

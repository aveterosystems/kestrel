//! How the copper of an area is made, beyond where it is and how far it keeps away.

use std::collections::BTreeMap;

use crate::{LayerId, MM, Nm, Point};

/// How one area is poured. The usual one is solid, with sharp corners and without islands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pour {
    pub style: PourStyle,
    pub corners: Corners,
    pub islands: Islands,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum PourStyle {
    #[default]
    Solid,
    Hatched(Hatch),
}

/// A grid of lines in place of solid copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Hatch {
    /// Width of the lines.
    pub width: Nm,
    /// Between the edges of two lines.
    pub gap: Nm,
    /// Degrees, anticlockwise.
    pub angle: f64,
    pub smoothing: Smoothing,
    /// How far the corners of a hole are smoothed, as a share of half the gap.
    pub smoothed: f64,
    /// A hole cut by the edge to less than this share of a whole one is filled.
    pub smallest_hole: f64,
    /// Moves the grid on single layers. The others go by [`DesignSettings`](crate::DesignSettings).
    pub offsets: BTreeMap<LayerId, Point>,
}

impl Default for Hatch {
    fn default() -> Self {
        Self {
            width: MM,
            gap: MM * 3 / 2,
            angle: 0.0,
            smoothing: Smoothing::None,
            smoothed: 0.1,
            smallest_hole: 0.3,
            offsets: BTreeMap::new(),
        }
    }
}

/// The corners of the holes in a hatch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Smoothing {
    #[default]
    None,
    Chamfer,
    Fillet,
    /// A fillet made of twice as many lines.
    FineFillet,
}

/// The corners of an area's outline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corners {
    #[default]
    Sharp,
    /// Cut by this much along each side.
    Chamfer(Nm),
    /// Rounded with this radius.
    Fillet(Nm),
}

/// Pieces of copper that no pad of their net reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Islands {
    #[default]
    Remove,
    Keep,
    /// Remove those with less than this area, in square nanometres.
    RemoveBelow(f64),
}

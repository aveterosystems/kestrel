//! How areas are filled, where the board model does not say.
//!
//! What is left out here is filled as KiCad fills a new area: solid, with sharp corners and
//! without islands.
//!
//! shortcut: these are KiCad settings the model has no room for yet, so whoever reads the file
//! hands them over beside the board; move them into `ecad_model::Zone` and `ecad_model::Pad` when
//! the reader fills them in.

use std::collections::HashMap;

use ecad_model::{LayerId, MM, Nm, PadJoin, Point};

/// An area of a board: a place in its list of zones, or in the list of one of its footprints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AreaId {
    pub footprint: Option<u32>,
    pub index: u32,
}

impl AreaId {
    /// An area that stands on the board itself.
    pub fn on_board(index: usize) -> Self {
        Self {
            footprint: None,
            index: index as u32,
        }
    }
}

/// A pad of a board: a place in its list of footprints, then in the footprint's list of pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PadId {
    pub footprint: u32,
    pub index: u32,
}

/// The settings of a whole board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// Areas that are not here have the usual [`Pour`].
    pub pours: HashMap<AreaId, Pour>,
    /// Pads that are not here join as their area says.
    pub pads: HashMap<PadId, PadJoining>,
    /// Let fillets add copper in the inner corners of an area, a little outside its outline.
    pub outside_fillets: bool,
}

/// How one area is poured.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pour {
    pub style: Style,
    pub corners: Corners,
    pub islands: Islands,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Style {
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
    /// Moves the grid, layer by layer.
    pub offsets: HashMap<LayerId, Point>,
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
            offsets: HashMap::new(),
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

/// How a pad joins the copper round it. `None` takes what the area says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadJoining {
    pub join: Option<PadJoin>,
    pub gap: Option<Nm>,
    pub spoke_width: Option<Nm>,
    /// Of the first spoke, in degrees from the pad's own right. `None` is 45 for round pads and 90
    /// for the rest.
    pub spoke_angle: Option<f64>,
    /// Keep clear of a custom pad's hull instead of its real shape.
    pub hull: bool,
}

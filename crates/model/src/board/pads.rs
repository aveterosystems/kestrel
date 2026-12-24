//! The pads of a footprint.

use std::sync::Arc;

use crate::{LayerSet, NetId, Nm, PadJoin, Point, Shape, Source};

/// How a pad is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKind {
    Smd,
    Through,
    /// A hole without copper.
    Unplated,
    /// On copper and mask but with no paste, such as an edge connector.
    Edge,
}

/// The outline of a pad.
#[derive(Clone, Debug, PartialEq)]
pub enum PadShape {
    Circle,
    Rect,
    Oval,
    /// Corner radius as a share of the shorter side.
    RoundRect {
        ratio: f64,
    },
    /// `delta` is how much longer one side is than the other, in x and y.
    Trapezoid {
        delta: Point,
    },
    /// Cut corners, top left first and then clockwise, as a share of the shorter side.
    Chamfered {
        ratio: f64,
        round: f64,
        corners: [bool; 4],
    },
    /// An anchor (a circle, or a box when `rect`) joined with drawn shapes, all relative to the pad.
    Custom {
        rect: bool,
        parts: Vec<Shape>,
    },
}

/// Where a pin meets the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub number: Arc<str>,
    pub kind: PadKind,
    pub shape: PadShape,
    /// Relative to the footprint.
    pub at: Point,
    /// On the board, whatever the footprint's own angle.
    pub angle: f64,
    pub size: (Nm, Nm),
    /// From the hole to the middle of the copper, turned with the pad.
    pub offset: Point,
    /// Width and height of the hole. They differ for a slot.
    pub drill: Option<(Nm, Nm)>,
    pub layers: LayerSet,
    pub net: NetId,
    /// The pin's name in the schematic.
    pub function: Option<Arc<str>>,
    pub mask_margin: Option<Nm>,
    pub paste_margin: Option<Nm>,
    pub paste_ratio: Option<f64>,
    pub clearance: Option<Nm>,
    pub joining: PadJoining,
    pub src: Source,
}

/// How a pad asks to be joined to the areas of its net. `None` leaves it to the rules and the area.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadJoining {
    pub join: Option<PadJoin>,
    pub gap: Option<Nm>,
    pub spoke_width: Option<Nm>,
    /// Of the first spoke, in degrees from the pad's own right. `None` is 45 for round pads and 90
    /// for the rest.
    pub spoke_angle: Option<f64>,
    /// Copper keeps clear of a custom pad's hull instead of its real shape.
    pub hull: bool,
}

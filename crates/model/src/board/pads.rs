//! The pads of a footprint.

use std::borrow::Cow;
use std::sync::Arc;

use crate::{LayerId, LayerSet, Machining, NetId, Nm, PadJoin, Point, Shape, Source, Teardrop};

/// How a pad is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadKind {
    #[default]
    Smd,
    Through,
    /// A hole without copper.
    Unplated,
    /// On copper and mask but with no paste, such as an edge connector.
    Edge,
}

/// What a pad is for, when that changes how it is checked or made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadUse {
    #[default]
    Plain,
    Bga,
    GlobalFiducial,
    LocalFiducial,
    TestPoint,
    Heatsink,
    /// Cut through by the board's edge.
    Castellated,
    Mechanical,
    PressFit,
}

/// The outline of a pad.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PadShape {
    Circle,
    #[default]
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
    /// An anchor (a circle, or a box when `rect`) joined with drawn shapes, all relative to the pad. They are
    /// on every layer the look is for, whatever they say themselves.
    Custom {
        rect: bool,
        parts: Vec<Shape>,
    },
}

/// Where a pin meets the board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub number: Arc<str>,
    pub kind: PadKind,
    pub used_as: PadUse,
    pub shape: PadShape,
    /// Relative to the footprint.
    pub at: Point,
    /// On the board, whatever the footprint's own angle.
    pub angle: f64,
    pub size: (Nm, Nm),
    /// From the hole to the middle of the copper, turned with the pad.
    pub offset: Point,
    /// Layers where its copper looks different. Usually none.
    pub others: Vec<PadLook>,
    /// Width and height of the hole. They differ for a slot.
    pub drill: Option<(Nm, Nm)>,
    pub machining: Option<Box<Machining>>,
    pub layers: LayerSet,
    pub net: NetId,
    /// The pin's name in the schematic.
    pub function: Option<Arc<str>>,
    /// The kind of pin in the schematic, in KiCad's words. Usually empty when it has none.
    pub pin_type: Arc<str>,
    pub mask_margin: Option<Nm>,
    pub paste_margin: Option<Nm>,
    pub paste_ratio: Option<f64>,
    pub clearance: Option<Nm>,
    pub joining: PadJoining,
    pub teardrop: Teardrop,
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

/// What a pad looks like on some layers, instead of what the pad itself says.
#[derive(Clone, Debug, PartialEq)]
pub struct PadLook {
    /// Copper, and the mask and paste over it.
    pub layers: LayerSet,
    pub shape: PadShape,
    pub size: (Nm, Nm),
    pub offset: Point,
}

impl Pad {
    /// The pad as it is on one layer, with the shape, size and offset it has there.
    pub fn on(&self, layer: LayerId) -> Cow<'_, Self> {
        match self.others.iter().find(|look| look.layers.contains(layer)) {
            None => Cow::Borrowed(self),
            Some(look) => Cow::Owned(Self {
                shape: look.shape.clone(),
                size: look.size,
                offset: look.offset,
                ..self.clone()
            }),
        }
    }

    /// Some layers in groups where it looks the same, each with the pad as it is there.
    pub fn looks(&self, among: LayerSet) -> impl Iterator<Item = (LayerSet, Cow<'_, Self>)> {
        let special = self.others.iter().fold(0, |all, look| all | look.layers.0);
        let usual = LayerSet(among.0 & !special);
        let others = self.others.iter().filter_map(move |look| {
            let layers = LayerSet(among.0 & look.layers.0);
            Some((layers, self.on(layers.iter().next()?)))
        });
        std::iter::once((usual, Cow::Borrowed(self)))
            .filter(|(layers, _)| layers.0 != 0)
            .chain(others)
    }
}

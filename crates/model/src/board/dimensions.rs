//! Dimensions: what they measure and how they are drawn. What is on the board of one are the lines and the text that
//! `ecad_dimension` makes of it, which share its number.

use std::sync::Arc;

use crate::{LayerId, Nm, Point, Text};

/// A measure drawn on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Dimension {
    pub kind: DimensionKind,
    /// The first place that is measured from. The middle of a circle, or what a leader points at.
    pub start: Point,
    pub end: Point,
    /// How far the crossbar is from the measured places. The sign says on which side.
    pub height: Nm,
    pub layer: LayerId,
    pub style: DimensionStyle,
    pub value: DimensionValue,
    pub text_place: TextPlace,
    /// Whether the text turns with the crossbar.
    pub is_aligned: bool,
    /// `None` for the mark of a centre.
    pub text: Option<Text>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimensionKind {
    /// From one place to another, whatever its direction.
    Aligned,
    /// How far apart two places are across, or down where it is upright.
    Orthogonal { is_upright: bool },
    /// From the middle of a circle to its edge, and on by so much to the bend.
    Radial { on: Nm },
    /// An arrow from a text to a place.
    Leader { frame: TextBorder },
    /// A cross at the middle of something.
    Centre,
}

/// What is drawn round the text of a leader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextBorder {
    #[default]
    None,
    Box,
    Circle,
}

/// How its lines are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DimensionStyle {
    pub line_width: Nm,
    pub arrow: Nm,
    /// Whether the arrows point inwards, from outside the measured places.
    pub is_inward: bool,
    /// What is left open next to a measured place.
    pub gap: Nm,
    /// How far lines go past the crossbar.
    pub past: Nm,
}

/// What its text says.
#[derive(Clone, Debug, PartialEq)]
pub struct DimensionValue {
    /// Instead of what is measured.
    pub said: Option<Arc<str>>,
    pub prefix: Arc<str>,
    pub suffix: Arc<str>,
    /// `None` for the unit of whoever looks at the board.
    pub unit: Option<DimensionUnit>,
    pub unit_shown: UnitShown,
    /// As KiCad numbers it: up to 5 it is how many decimals there are, and from 6 up that depends on the unit.
    pub precision: u8,
    /// Leaves out noughts at the end.
    pub is_short: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimensionUnit {
    Inches,
    Mils,
    Millimetres,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnitShown {
    #[default]
    No,
    /// "10 mm".
    Plain,
    /// "10 (mm)".
    InBrackets,
}

/// Where the text stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextPlace {
    /// Beside the crossbar.
    #[default]
    Outside,
    /// On the crossbar, which has a gap for it.
    Inline,
    /// Where it was put.
    Free,
}

//! The 3D body of a part, described by the sizes in its drawing, each with where it is from.
//!
//! A [`Body`] is a list of solids with what is cut out of them, and pins that are shaped from the pads of a footprint.
//! Places are those of the footprint: x to the right and y down from its origin, in millimetres, and z up from the board.
//!
//! - this file: what a body is made of; `material`: its colours; `origin`: where a size is from
//! - `lines`: reading it from lines of text, one for each solid; `written`: writing it that way
//! - `shaping`: a solid as triangles; `carving`: taking one out of another
//! - `pins`: pins from pads; `feet`: the pads they stand on
//! - `built`: the whole of it for one footprint
//! - `touching`: which of its pieces touch, and which are inside another; `checks`: whether it is right
//! - `told`: what it is made of in a few words
//! - `facts`: what a footprint asks of a body; `picture`: what it looks like from four sides
//! - `changing`: its parts, for changing it by hand; `typing`: their figures and words; `sources`: where those are from
//! - `file`: the STEP file, which keeps the description too; `starting`: going on from a generic model

mod built;
mod carving;
mod changing;
#[cfg(test)]
mod changing_tests;
mod checks;
mod facts;
mod feet;
mod file;
mod lines;
mod material;
mod origin;
mod picture;
mod pins;
mod shaping;
mod sources;
mod starting;
#[cfg(test)]
mod tests;
mod told;
mod touching;
mod typing;
mod written;

use ecad_model::Nm;

use crate::footprint::Size;

pub use built::{Built, Piece};
pub use changing::Part;
pub use checks::{Checked, check};
pub use facts::facts;
pub use file::{description, step};
pub use lines::number;
pub use material::Material;
pub use origin::Origin;
pub use picture::{Picture, picture};
pub use starting::from_generic;
pub use told::Told;
pub use typing::{DIRECTIONS, Length, Whole, Word};

/// See the [module](self).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    /// Where its sizes are from, which each of them names by its place here.
    pub sources: Vec<Origin>,
    pub solids: Vec<Solid>,
    pub pins: Vec<Pins>,
    /// The greatest length, width and height that the drawing gives, along x, y and z.
    pub total: Option<([Size; 3], usize)>,
    /// Why it isn't as the footprint draws it on the fabrication layer.
    pub differs: Option<String>,
    /// The sides of the footprint where it goes over the edge of the board.
    pub over: Vec<Edge>,
}

/// A size or a place, and which of the body's sources it is from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Figure {
    pub is: Nm,
    pub from: usize,
}

/// Something solid, as often as its rows say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solid {
    pub material: Material,
    pub shape: Shape,
    pub rows: Vec<Row>,
    /// What is taken out of each copy.
    pub cuts: Vec<Cut>,
}

/// Something that is taken out of a solid. Its place is that in the footprint, for the first copy of the solid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cut {
    pub shape: Shape,
    pub rows: Vec<Row>,
}

/// Copies at a step from each other, the first of which is the solid itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub count: usize,
    pub step: [Figure; 3],
}

/// A shape and the room it takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub form: Form,
    /// The axis it is raised along.
    pub along: Axis,
    /// Its middle in x and y, and its lowest z.
    pub at: [Figure; 3],
    /// How far it reaches along x, y and z. An outline only has that along its axis.
    pub size: [Figure; 3],
    /// Its edges are cut back at 45°: at the top for one that stands up, and at both ends for one that lies.
    pub chamfer: Figure,
    /// The same edges are rounded instead.
    pub round: Figure,
    /// The radius of the corners of a box, seen along its axis.
    pub corners: Figure,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Form {
    #[default]
    Box,
    Cylinder,
    /// Corners from `at`: x and y of one that stands up, y and z along x, and x and z along y.
    Outline(Vec<[Figure; 2]>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    #[default]
    Z,
}

impl Axis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    pub fn name(self) -> &'static str {
        ["x", "y", "z"][self as usize]
    }
}

/// A side of the footprint, seen from above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    pub fn name(self) -> &'static str {
        ["left", "right", "top", "bottom"][self as usize]
    }
}

/// Pins that stand on the pads of the footprint.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins {
    pub kind: PinKind,
    pub material: Material,
    /// The numbers of their pads. Without any they are for all that no other pins name.
    pub pads: Vec<String>,
    /// Across x and y of a straight pin, or one size for a round one. The width and thickness of a bent one. The width,
    /// length and thickness of a flat one.
    pub size: Vec<Figure>,
    /// How far a straight pin goes below the top of the board.
    pub below: Figure,
    /// How high a straight pin goes, into the body.
    pub up: Figure,
    /// How high a bent pin comes out of the body, to its underside.
    pub out: Figure,
    /// How far a bent pin lies on the board.
    pub foot: Figure,
    /// From the tips on one side to those on the other, along x and y. One size is for both.
    pub span: Vec<Figure>,
    /// Which source says so, where there is no size, as for pads without a pin.
    pub from: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PinKind {
    /// Through the board.
    #[default]
    Straight,
    /// Bent down and out.
    Gull,
    /// Bent down and under the body.
    J,
    /// Flat on the board, under the body or beside it.
    Flat,
    /// The pads have none.
    Without,
}

impl PinKind {
    pub const ALL: [Self; 5] = [Self::Straight, Self::Gull, Self::J, Self::Flat, Self::Without];

    /// Its word in the lines of a description.
    pub fn name(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::Gull => "gull",
            Self::J => "j",
            Self::Flat => "flat",
            Self::Without => "none",
        }
    }
}

impl Figure {
    pub fn new(is: Nm, from: usize) -> Self {
        Self { is, from }
    }

    pub fn mm(self) -> f64 {
        ecad_model::to_mm(self.is)
    }
}

//! What the circuit needs of a layout, as plain data.

use ecad_model::{Nm, Rect};

/// Parts are put on a grid, so one that is this far from the edge is at it.
pub const AT_EDGE: Nm = 300_000;

/// A pad, by the place of its part in the board's list and its own in the part's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PadRef {
    pub part: u32,
    pub pad: u32,
}

/// What is to be near something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Pad(PadRef),
    /// The closest edge of a part.
    Part(u32),
}

/// Which way the parts of a line run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    /// Whichever suits.
    Any,
    Across,
    Down,
}

/// One thing the circuit asks for. Parts are places in the board's list of parts.
#[derive(Clone, Debug, PartialEq)]
pub enum Need {
    /// Not further than this from a pad, from middle to middle.
    Near {
        thing: Thing,
        to: PadRef,
        distance: Nm,
    },
    /// A loop of current through these pads in order and back to the first, with as small an area as can be.
    Loop(Vec<PadRef>),
    /// In this order along a straight line, from either end.
    Line {
        parts: Vec<u32>,
        run: Run,
    },
    /// Close to each other, with nothing in between that need not be.
    Together(Vec<u32>),
    /// A chip with the small parts that are there for it, or a circuit as small. They are laid out by themselves, as
    /// close and in line as they go, and then placed as one.
    Module(Vec<u32>),
    /// A circuit of its own: its parts as close as they can be, and further from all others than from each other.
    Block(Vec<u32>),
    /// At the edge of the board. `faces` is the direction out of the board in the part's own drawing, in degrees
    /// anticlockwise from its right, and `overhang` how far its body sticks out.
    Edge {
        part: u32,
        faces: f64,
        overhang: Nm,
    },
    /// At least so far apart, from body to body.
    Apart {
        a: u32,
        b: u32,
        distance: Nm,
    },
    /// Room beside a part that others keep off wherever they can, for what is written there. `faces` is as for `Edge`.
    Free {
        part: u32,
        faces: f64,
        depth: Nm,
    },
    /// Small parts square in front of the pins of a connector, row behind row, each by the pad that faces its pin.
    /// `faces` is the way from the pins to them, as for `Edge`. What has no room there goes elsewhere.
    InFront {
        part: u32,
        faces: f64,
        rows: Vec<Vec<PadRef>>,
    },
    /// Nets that carry the whole current of the board. The weight is what their length counts for, against 1 for others.
    Short(Vec<ecad_model::NetId>),
    /// In the middle of the board, with room on every side for what leads away from it.
    Middle { part: u32 },
    /// All on the side of the first of them that stays, or else of one with a side of its own, or of the first.
    SameSide(Vec<u32>),
    OnSide {
        part: u32,
        side: ecad_model::Side,
    },
    /// Turned by exactly this angle, in degrees.
    Turned {
        part: u32,
        angle: f64,
    },
    /// Channels of a circuit that is there several times, each with its parts in the same order. All are laid out like
    /// the first, and turned the same way where there is room for that.
    Alike(Vec<Vec<u32>>),
    /// With all of their bodies inside an area. `firm` is whether a layout that has them outside is a bad one.
    Within {
        parts: Vec<u32>,
        area: Rect,
        firm: bool,
    },
}

/// A need and how much it counts: 1 is as much as a millimetre of wire for each millimetre it is off.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub need: Need,
    pub weight: f64,
}

impl Need {
    /// The parts it is about.
    pub fn parts(&self) -> Vec<u32> {
        let thing = |thing: &Thing| match thing {
            Thing::Pad(pad) => pad.part,
            Thing::Part(part) => *part,
        };
        match self {
            Self::Near { thing: t, to, .. } => vec![thing(t), to.part],
            Self::Loop(pads) => pads.iter().map(|p| p.part).collect(),
            Self::Line { parts, .. } | Self::Module(parts) | Self::Together(parts) | Self::Block(parts) | Self::SameSide(parts) => {
                parts.clone()
            }
            Self::Edge { part, .. }
            | Self::Free { part, .. }
            | Self::Middle { part }
            | Self::OnSide { part, .. }
            | Self::Turned { part, .. } => vec![*part],
            Self::Apart { a, b, .. } => vec![*a, *b],
            Self::Alike(channels) => channels.concat(),
            Self::Within { parts, .. } => parts.clone(),
            Self::Short(_) => Vec::new(),
            Self::InFront { part, rows, .. } => {
                let own = std::iter::once(*part);
                own.chain(rows.iter().flatten().map(|pad| pad.part)).collect()
            }
        }
    }

    pub(crate) fn pads(&self) -> Vec<PadRef> {
        match self {
            Self::Near { thing, to, .. } => match thing {
                Thing::Pad(pad) => vec![*pad, *to],
                Thing::Part(_) => vec![*to],
            },
            Self::Loop(pads) => pads.clone(),
            Self::InFront { rows, .. } => rows.concat(),
            _ => Vec::new(),
        }
    }
}

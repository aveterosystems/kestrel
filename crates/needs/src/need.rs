//! What a need is: what it asks of the layout, why, how sure that is, and who says so.

use std::sync::Arc;

use ecad_model::{Board, Footprint, Nm, Rect};
use serde::{Deserialize, Serialize};

use crate::file::{corners, millimetres, some_millimetres};

/// One thing that a circuit needs of its layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    pub kind: Kind,
    pub ask: Ask,
    /// Why, in a sentence for the user.
    pub reason: String,
    pub sure: Sure,
    pub origin: Origin,
}

/// What a need is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A small capacitor at a supply pin.
    Decoupling,
    /// A larger one that serves a whole net or part.
    Bulk,
    /// A capacitor at the input or at the output of a regulator or a power switch.
    Input,
    Output,
    Bootstrap,
    /// The capacitor that a charge pump moves its charge with.
    Flying,
    Inductor,
    /// The path of a converter that its current is switched in.
    HotLoop,
    Snubber,
    Feedback,
    /// A part that sets something at a pin: a current limit, a time, a frequency.
    Setting,
    Reset,
    Crystal,
    CrystalCapacitor,
    CrystalResistor,
    Sense,
    /// Protection against electrostatic discharge.
    Protection,
    /// A resistor in series at the driver.
    Series,
    Matching,
    Antenna,
    Pull,
    Edge,
    /// Small parts that belong with a large one.
    Group,
    /// What a document or the user asks for and none of these names.
    Other,
}

/// What a need asks for. Lengths are from the edge of one pad to that of the other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask {
    /// A part, or one pin of it, close to a pin.
    Near {
        what: Spot,
        to: PinName,
        /// As far as it may be. `None` when no source gives a figure, and then it is as close as it goes.
        #[serde(default, rename = "limit_mm", with = "some_millimetres")]
        limit: Option<Nm>,
        /// How much it counts against other needs, up to 1.
        weight: f64,
    },
    /// Pads that a current goes round by, in its order. The area inside is to be as small as it goes.
    Loop { pads: Vec<PinName> },
    /// Pads that a signal passes in this order, each further from the first than the one before it.
    Order { pads: Vec<PinName> },
    /// Parts that stay together. The first is the one the others belong with.
    Together { parts: Vec<Arc<str>> },
    /// A part at the edge of the board.
    Edge { part: Arc<str> },
    /// A part that stays away from another one, or from all others.
    Apart {
        part: Arc<str>,
        #[serde(default)]
        from: Option<Arc<str>>,
        #[serde(rename = "least_mm", with = "millimetres")]
        least: Nm,
    },
    /// Parts on one side of the board.
    SameSide { parts: Vec<Arc<str>> },
    /// Parts in an area of the board that is theirs. When it isn't firm they go there if they can.
    Within {
        parts: Vec<Arc<str>>,
        #[serde(rename = "corners_mm", with = "corners")]
        area: Rect,
        firm: bool,
    },
}

/// A part or one of its pins.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Spot {
    /// By its id, see [`part_id`].
    Part(Arc<str>),
    Pin(PinName),
}

/// A pin of a part.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PinName {
    /// The id of the part, see [`part_id`].
    pub part: Arc<str>,
    /// As on its pad.
    pub number: Arc<str>,
}

/// How sure it is that a need is right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sure {
    /// It could well be something else.
    Unsure,
    Likely,
    /// Nothing else fits the circuit.
    Certain,
}

/// Who says that a need is there. A later one counts for more than an earlier one.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// It was found in the circuit, by the rule of the document if there is one. Without one it is a rule of thumb.
    Found(Option<&'static Rule>),
    /// The document of a part says it.
    Document(Document),
    User,
}

/// A published rule.
#[derive(Debug, PartialEq, Eq)]
pub struct Rule {
    pub title: &'static str,
    /// The number the publisher gives it, or where it is on the web.
    pub number: &'static str,
    pub page: &'static str,
    /// What it says, in short.
    pub says: &'static str,
}

/// Where in a document something is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    pub title: String,
    pub page: String,
    pub address: String,
}

/// What a need is known by. Two needs with the same key say something of the same thing, and one of them wins.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Near(Spot),
    Loop(Arc<str>),
    Order(PinName),
    Together(Arc<str>),
    Edge(Arc<str>),
    Apart(Arc<str>, Option<Arc<str>>),
    SameSide(Arc<str>),
    Within(Arc<str>),
}

impl Ask {
    /// The ids of the parts it is about.
    pub fn parts(&self) -> Vec<&Arc<str>> {
        match self {
            Self::Near { what, to, .. } => vec![what.part(), &to.part],
            Self::Loop { pads } | Self::Order { pads } => pads.iter().map(|pad| &pad.part).collect(),
            Self::Together { parts } | Self::SameSide { parts } | Self::Within { parts, .. } => parts.iter().collect(),
            Self::Edge { part } => vec![part],
            Self::Apart { part, from, .. } => from.iter().chain([part]).collect(),
        }
    }

    /// What it is known by, or nothing when it names no part.
    pub fn key(&self) -> Option<Key> {
        Some(match self {
            Self::Near { what, .. } => Key::Near(what.clone()),
            Self::Loop { pads } => Key::Loop(pads.first()?.part.clone()),
            Self::Order { pads } => Key::Order(pads.first()?.clone()),
            Self::Together { parts } => Key::Together(parts.first()?.clone()),
            Self::Edge { part } => Key::Edge(part.clone()),
            Self::Apart { part, from, .. } => Key::Apart(part.clone(), from.clone()),
            Self::SameSide { parts } => Key::SameSide(parts.first()?.clone()),
            Self::Within { parts, .. } => Key::Within(parts.first()?.clone()),
        })
    }
}

impl Key {
    /// Whether two mean the same thing. What is said of a whole part is said of each of its pins as well.
    pub fn means(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Near(a), Self::Near(b)) if matches!(a, Spot::Part(_)) || matches!(b, Spot::Part(_)) => {
                a.part() == b.part()
            }
            // It is as far from one as from the other.
            (Self::Apart(a, Some(b)), Self::Apart(c, Some(d))) => (a, b) == (c, d) || (a, b) == (d, c),
            _ => self == other,
        }
    }
}

impl Need {
    /// Whether it says something of what a key stands for.
    pub fn is_about(&self, key: &Key) -> bool {
        self.ask.key().is_some_and(|own| own.means(key))
    }
}

impl Origin {
    pub(crate) fn rank(&self) -> u8 {
        match self {
            Self::Found(_) => 0,
            Self::Document(_) => 1,
            Self::User => 2,
        }
    }
}

impl Spot {
    /// The id of the part it is on.
    pub fn part(&self) -> &Arc<str> {
        match self {
            Self::Part(part) => part,
            Self::Pin(pin) => &pin.part,
        }
    }
}

/// What a part is called here: the path of its symbol, which stays when it gets another number or footprint. A part
/// that no symbol stands for goes by the uuid of its footprint.
pub fn part_id(footprint: &Footprint) -> Arc<str> {
    let path = footprint.path.as_ref().filter(|path| !path.is_empty());
    path.unwrap_or(&footprint.uuid).clone()
}

/// The place in [`Board::footprints`] of the part with this id.
pub fn part_with(board: &Board, id: &str) -> Option<usize> {
    board.footprints.iter().position(|f| *part_id(f) == *id)
}

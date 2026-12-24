//! Footprints: the parts on a board.

use std::sync::Arc;

use crate::{Nm, Pad, PadJoin, Placement, Shape, Side, Source, Text, Zone};

/// A part on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Footprint {
    /// Library and name, such as `Capacitor_SMD:C_0402_1005Metric`.
    pub library: Arc<str>,
    pub uuid: Arc<str>,
    /// Pads, shapes and texts below are relative to this. A footprint on the bottom is stored
    /// already turned over, so this is only ever a turn and a move.
    pub place: Placement,
    pub side: Side,
    pub locked: bool,
    /// Reference, value and the rest, in file order.
    pub properties: Vec<Property>,
    pub description: Option<Arc<str>>,
    /// Which symbol it belongs to: the uuids of its sheets, then of the symbol.
    pub path: Option<Arc<str>>,
    pub flags: FootprintFlags,
    pub pads: Vec<Pad>,
    pub shapes: Vec<Shape>,
    pub texts: Vec<Text>,
    /// These are where they are on the board, not in the footprint's own coordinates.
    pub zones: Vec<Arc<Zone>>,
    pub models: Vec<Model3d>,
    /// Pad numbers that are meant to touch, for net ties.
    pub net_ties: Vec<Vec<Arc<str>>>,
    pub clearance: Option<Nm>,
    /// How its pads are joined to areas where they do not say so themselves.
    pub pad_join: Option<PadJoin>,
    /// What it was made from, for a part that got its footprint in the app.
    pub template: Option<Arc<Template>>,
    pub src: Source,
}

/// A footprint in its library, which saving starts from, as it says more than the model holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    /// The library's file.
    pub text: Arc<str>,
    /// The kind of the pin on each pad, in KiCad's words. Empty where there is none.
    pub pin_types: Vec<Arc<str>>,
}

impl Footprint {
    /// The value of a property, if it is there.
    pub fn property(&self, name: &str) -> Option<&str> {
        self.properties.iter().find(|p| &*p.name == name).map(|p| &*p.value)
    }

    /// Its reference, such as `R1`, or nothing.
    pub fn reference(&self) -> &str {
        self.property("Reference").unwrap_or("")
    }

    /// Its value, such as `10k`, or nothing.
    pub fn value(&self) -> &str {
        self.property("Value").unwrap_or("")
    }
}

/// What a footprint is, and which lists leave it out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FootprintFlags {
    pub smd: bool,
    pub through_hole: bool,
    pub board_only: bool,
    pub not_in_bom: bool,
    pub not_in_positions: bool,
    pub do_not_fit: bool,
}

/// A name and a value the user gave, such as the reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: Arc<str>,
    pub value: Arc<str>,
    /// How it is drawn. `None` when the file gives it no place.
    pub text: Option<Text>,
}

/// The solid a footprint shows in 3D.
#[derive(Clone, Debug, PartialEq)]
pub struct Model3d {
    /// As written, with its path variables.
    pub path: Arc<str>,
    pub visible: bool,
    pub opacity: f64,
    /// Millimetres.
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    /// Degrees.
    pub rotate: [f64; 3],
}

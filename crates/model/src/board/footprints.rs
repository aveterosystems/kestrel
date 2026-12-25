//! Footprints: the parts on a board.

use std::sync::Arc;

use crate::{LayerSet, Nm, Pad, PadJoin, Placement, Shape, Side, Source, Text, Zone};

/// A part on the board.
#[derive(Clone, Debug, Default, PartialEq)]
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
    pub private: Private,
    /// These are where they are on the board, not in the footprint's own coordinates.
    pub zones: Vec<Arc<Zone>>,
    pub models: Vec<Model3d>,
    /// Pad numbers that are meant to touch, for net ties.
    pub net_ties: Vec<Vec<Arc<str>>>,
    /// The numbers of pads that are joined inside the part.
    pub joined_pads: Vec<Vec<Arc<str>>>,
    /// Pads with one number are joined inside the part.
    pub same_numbers_join: bool,
    pub clearance: Option<Nm>,
    /// How its pads are joined to areas where they do not say so themselves.
    pub pad_join: Option<PadJoin>,
    /// The library's file, for a part that got its footprint in the app. Saving starts from it, as it says more than
    /// the model holds.
    pub template: Option<Arc<str>>,
    pub src: Source,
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

/// Drawings that only the library shows. They are not on the board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Private {
    /// The layers whose drawings and texts are private in this footprint.
    pub layers: LayerSet,
    pub shapes: Vec<Shape>,
    pub texts: Vec<Text>,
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

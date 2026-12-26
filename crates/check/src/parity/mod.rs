//! What differs between a schematic and its board, as changes that would make them agree.
//!
//! [`compare`] gives one [`Difference`] for each thing to change on the board, so that a list of
//! them can be shown, accepted one by one and carried out. The board is never changed here.
//!
//! - `parts`: the parts a schematic asks for, with their fields, flags and the nets of their pins.
//! - `pairs`: which footprint stands for which part.
//! - `properties`: values, footprints, fields and flags that differ.
//! - `pads`: nets that differ, pad by pad.
//! - `net_names`: nets that only have another name.
//! - `sentences`: how a change reads.

mod net_names;
mod pads;
mod pairs;
mod parts;
mod properties;
mod sentences;

use std::sync::Arc;

use ecad_model::{Board, PinKind, Schematic};
use ecad_nets::Nets;

use crate::erc::Spot;

pub use net_names::{NewName, renamed_nets};
pub use pads::can_join;

/// How a part finds its footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    /// By the reference alone, as KiCad's own check does. A part with a new reference is then
    /// missing, and its footprint is too many.
    References,
    /// By the symbol a footprint was made for, and by the reference where that finds nothing. This
    /// is the one to update a board with, as parts keep their place under a new reference.
    Links,
}

/// A part of the schematic, with everything a new footprint for it needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub reference: String,
    pub value: String,
    /// Library and name. Empty when nobody chose one.
    pub footprint: String,
    /// Patterns that a footprint should fit, as the symbol has them.
    pub filters: Vec<String>,
    /// All but the reference, the value and the footprint, with variables filled in.
    pub fields: Vec<(String, String)>,
    pub not_in_bom: bool,
    pub not_in_positions: bool,
    pub do_not_fit: bool,
    /// The symbols it is drawn as, one for each unit, the main one first.
    pub symbols: Vec<Spot>,
    /// What [`Footprint::path`](ecad_model::Footprint::path) is for each of `symbols`.
    pub links: Vec<String>,
    /// The sheet the main one is on, as KiCad has it on the board: `/Power/`, and `/` for the top.
    pub sheet: String,
    /// The file of that sheet.
    pub sheet_file: Arc<str>,
    pub pins: Vec<PartPin>,
}

/// A pin of a part, which is one pad of its footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct PartPin {
    pub number: String,
    /// The pin's name, for [`Pad::function`](ecad_model::Pad::function).
    pub function: String,
    pub kind: PinKind,
    /// As on the board. Empty when it has none.
    pub net: Arc<str>,
    /// Marked as joining nothing.
    pub no_connect: bool,
}

/// Something a part and its footprint can both be marked with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    DoNotFit,
    NotInBom,
    NotInPositions,
}

/// What to do to the board. The footprint is [`Difference::footprint`], and pads are places in its
/// list.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Place a footprint for a part that has none.
    Add,
    /// Take away a footprint that no part asks for.
    Remove,
    /// Take away a footprint whose reference another one, given here, already has.
    RemoveRepeated(usize),
    /// Give it another reference.
    Rename(String),
    /// Note the symbol it stands for, as [`Footprint::path`](ecad_model::Footprint::path).
    Link(String),
    SetValue(String),
    /// Put this footprint of a library in its place.
    Replace(String),
    /// Set a field, or add it.
    SetField {
        name: String,
        value: String,
    },
    SetMark(Mark, bool),
    /// Move a pad to another net, or off all nets.
    MoveToNet {
        pad: usize,
        net: Option<Arc<str>>,
    },
    /// Nothing on the board alone puts this right: the pin has no pad, so the footprint or the
    /// symbol is the wrong one.
    MissingPad {
        number: String,
        net: Arc<str>,
    },
    /// Nothing on the board alone puts this right: the footprint does not fit these patterns.
    OddFootprint(Vec<String>),
}

/// One thing on the board that is not as the schematic has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub change: Change,
    /// The reference of the part, or of the footprint when no part asks for it.
    pub reference: String,
    /// The part itself. `None` when no part asks for the footprint.
    pub part: Option<Arc<Part>>,
    /// The symbols of the part. Empty when no part asks for the footprint.
    pub symbols: Vec<Spot>,
    /// A place in [`Board::footprints`]. `None` when it is still to be placed.
    pub footprint: Option<usize>,
    /// What differs, in a sentence.
    pub text: String,
}

impl Change {
    /// The name of such a finding in KiCad's project files, to look up how much it matters in
    /// [`DesignSettings::severities`](ecad_model::DesignSettings::severities). `None` for what
    /// KiCad does not check.
    pub fn key(&self) -> Option<&'static str> {
        Some(match self {
            Self::Add => "missing_footprint",
            Self::Remove => "extra_footprint",
            Self::RemoveRepeated(_) => "duplicate_footprints",
            Self::SetValue(_) | Self::Replace(_) | Self::SetMark(..) => "footprint_symbol_mismatch",
            Self::SetField { .. } => "footprint_symbol_field_mismatch",
            Self::MoveToNet { .. } | Self::MissingPad { .. } => "net_conflict",
            Self::OddFootprint(_) => "footprint_filters_mismatch",
            Self::Rename(_) | Self::Link(_) => return None,
        })
    }
}

/// Every part that belongs on the board, as KiCad's netlist has it: fields, the symbols it is drawn as, and the nets
/// of its pins. `nets` must be of this schematic.
pub fn netlist(schematic: &Schematic, nets: &Nets) -> Vec<Part> {
    parts::parts(schematic, nets)
}

/// Everything on the board that is not as the schematic has it. `nets` must be of this schematic.
/// Parts come in the order of the sheets, then footprints that no part asks for.
pub fn compare(schematic: &Schematic, nets: &Nets, board: &Board, by: Match) -> Vec<Difference> {
    let parts: Vec<Arc<Part>> = parts::parts(schematic, nets).into_iter().map(Arc::new).collect();
    let pairs = pairs::pair(&parts, board, by);
    let mut found = vec![];
    for (part, footprint) in parts.iter().zip(&pairs.of_parts) {
        let mut changes = vec![];
        match footprint {
            None => changes.push(Change::Add),
            Some(at) => {
                let footprint = &board.footprints[*at];
                if by == Match::Links {
                    pairs::check(part, footprint, &mut changes);
                }
                properties::check(part, footprint, &mut changes);
                pads::check(part, footprint, board, &mut changes);
            }
        }
        found.extend(changes.into_iter().map(|change| Difference {
            text: sentences::sentence(&change, Some(part), footprint.map(|f| &*board.footprints[f]), board),
            change,
            reference: part.reference.clone(),
            part: Some(part.clone()),
            symbols: part.symbols.clone(),
            footprint: *footprint,
        }));
    }
    found.extend(pairs.left.into_iter().map(|(at, change)| {
        let footprint = &*board.footprints[at];
        Difference {
            text: sentences::sentence(&change, None, Some(footprint), board),
            change,
            reference: footprint.reference().to_owned(),
            part: None,
            symbols: vec![],
            footprint: Some(at),
        }
    }));
    found
}

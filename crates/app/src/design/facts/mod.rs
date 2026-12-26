//! What the panels and tables show, worked out once when a design is opened.
//!
//! - `board`: what comes from the board: its copper, nets, parts and size
//! - `holes`: its holes by size
//! - `follow`: keeping it to the numbers of the board after an edit
//! - `schematic`: what comes from the schematic: its sheets and symbols, and how its nets match those of the board

mod board;
mod follow;
mod holes;
mod schematic;

use std::{collections::HashMap, sync::Arc};

use ecad_model::{Board, LayerId, NetId, Nm, Schematic};
use ecad_nets::Nets;

pub(crate) use holes::Holes;

/// What is known of one net.
#[derive(Clone, Debug, Default)]
pub(crate) struct NetFacts {
    pub tracks: usize,
    pub vias: usize,
    pub width: (Nm, Nm),
    /// Length and number of tracks on each copper layer, from the top.
    pub by_layer: Vec<(f64, usize)>,
    /// The part and pad behind each pin, one per pad number.
    pub pins: Vec<(usize, usize)>,
    /// The least any of its tracks can carry for a 10 °C rise.
    pub amps: Option<f64>,
}

/// A use of a sheet, as a tree of them is written down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SheetLine {
    /// A place in [`Schematic::instances`].
    pub at: usize,
    pub deep: usize,
    pub parts: usize,
}

/// What the panels and tables show of a design.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts {
    pub copper: Vec<LayerId>,
    /// What each copper layer is for, in a word.
    pub role: Vec<String>,
    pub nets: Vec<NetFacts>,
    /// The nets worth listing, in name order: no loose pins.
    pub net_list: Vec<NetId>,
    /// Footprints that are parts, in reference order.
    pub part_list: Vec<usize>,
    /// The pads that are test points, as a part and a pad of it, in the order of the parts.
    pub test_points: Vec<(usize, usize)>,
    pub holes: Vec<Holes>,
    /// The symbols of each reference: the use of the sheet, and the symbol's place on it.
    pub symbols: HashMap<Arc<str>, Vec<(usize, u32)>>,
    /// The first part of each reference.
    pub part_of: HashMap<Arc<str>, usize>,
    /// Every use of a sheet under its parent, in page order.
    pub sheet_list: Vec<SheetLine>,
    /// The sheets each net is on.
    pub sheets_of: HashMap<NetId, Vec<usize>>,
    /// The board's name for each net of the schematic, by its number there.
    pub net_of: Vec<NetId>,
    /// Width and height of the outline.
    pub size: Option<(Nm, Nm)>,
}

impl Facts {
    pub(crate) fn new(board: &Board, schematic: &Schematic, drawn: &Nets) -> Self {
        let copper = board::copper_from_the_top(board);
        let part_list = board::parts(board);
        let symbols = schematic::symbols(schematic);
        let net_of = schematic::board_nets(board, drawn);
        let nets = board::net_facts(board, &copper);
        Self {
            role: board::roles(board, &copper),
            net_list: board::nets_to_list(board, &nets, &net_of),
            nets,
            part_of: board::part_of_reference(board),
            size: board::outline_size(board),
            sheet_list: schematic::sheet_list(schematic, &symbols),
            sheets_of: schematic::sheets_of_nets(drawn, &net_of),
            copper,
            test_points: board::test_points(board, &part_list),
            part_list,
            holes: holes::holes(board),
            symbols,
            net_of,
        }
    }
}

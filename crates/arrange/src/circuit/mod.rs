//! The circuit to draw, taken from the schematic and the request.
//!
//! In reading order:
//! - `pieces`: the parts to draw, one piece for each unit.
//! - `titles`: which groups they are in, and `straps` which go to the group of the chip they serve.
//! - `loosen`: takes what is drawn again off the sheet, with the wires that only served it.
//! - `joins`: which pins belong together in the end, whatever is drawn. The proof goes by it too.
//! - `kinds`: which nets are supplies and which grounds, and the symbols they have.
//! - `names`: what each net is called on the sheet.
//! - `origins`: where each net begins, `on_sheet` where those do that are there already, and `telling` whether its name is worth a label.
//! - `kept`: what has to be the same where only the places change, `wire_looks` how its wires look, and `notes` the texts
//!   that go with its parts.
//! - `before` finds pins and parts by the names a request uses, `asking` joins what it asks for, `sets` makes nets of
//!   that, `open_pins` marks what joins nothing, and `read` puts it together.

mod asking;
mod before;
mod joins;
mod kept;
mod kinds;
mod loosen;
mod names;
mod notes;
mod on_sheet;
mod open_pins;
mod origins;
mod pieces;
mod read;
mod sets;
mod straps;
mod telling;
mod titles;
mod wire_looks;

use std::sync::Arc;

use ecad_model::{PinDef, SymbolDef};

use crate::symbols::{Flag, Shown};

pub(crate) use joins::{Joins, PinKey, Who};
pub(crate) use kept::Kept;
pub(crate) use names::has_name;
pub(crate) use notes::Note;
pub(crate) use on_sheet::on_page;
pub(crate) use open_pins::marked;
pub(crate) use origins::Origins;
pub(crate) use read::{Reading, read, titled, whole_blocks};

/// What is to be drawn on one use of a sheet.
#[derive(Clone, Debug)]
pub(crate) struct Circuit {
    pub pieces: Vec<Piece>,
    pub nets: Vec<Net>,
    pub origins: Origins,
}

impl Circuit {
    /// Finds where each net begins, and puts KiCad's own signs to the group of that.
    fn new(pieces: Vec<Piece>, nets: Vec<Net>) -> Self {
        let mut circuit = Self {
            pieces,
            nets,
            origins: Origins::default(),
        };
        circuit.origins = Origins::of(&circuit);
        for n in 0..circuit.pieces.len() {
            let net = circuit.pieces[n].pins.iter().find_map(|pin| pin.net);
            let origin = net.and_then(|net| circuit.origins.of[net]);
            let is_near = |origin: usize| circuit.pieces[origin].section == circuit.pieces[n].section;
            if let Some(origin) = origin.filter(|&origin| circuit.pieces[n].is_sign() && is_near(origin)) {
                circuit.pieces[n].group = circuit.pieces[origin].group.clone();
            }
        }
        for net in 0..circuit.nets.len() {
            circuit.nets[net].is_telling |= telling::tells(&circuit, net);
        }
        circuit
    }

    /// Whether parts take their supply from a net, whatever it's called. A ground is none.
    pub fn is_supply(&self, net: usize) -> bool {
        origins::is_supply(self, net)
    }
}

/// One unit of a part that is to be drawn.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub def: Arc<SymbolDef>,
    pub id: Arc<str>,
    pub origin: Origin,
    pub reference: Arc<str>,
    /// What its reference and its value show on the sheet. Empty when they are hidden.
    pub texts: Vec<Shown>,
    pub unit: u32,
    pub body: u32,
    pub group: Option<Group>,
    /// The section of the sheet it has to stay in.
    pub section: usize,
    /// Fields that the request sets, by name.
    pub fields: Vec<(Arc<str>, Arc<str>)>,
    /// In the order of [`ecad_nets::pins`].
    pub pins: Vec<PiecePin>,
}

impl Piece {
    /// Its pins as its symbol has them.
    pub fn pin_defs(&self) -> Vec<&PinDef> {
        let here = self.def.units.iter();
        let here = here.filter(|u| [0, self.unit].contains(&u.unit) && [0, self.body].contains(&u.body));
        here.flat_map(|u| &u.pins).collect()
    }

    /// Whether it's drawn together with another one if they share a net.
    pub fn is_with(&self, other: &Self) -> bool {
        self.group == other.group && self.section == other.section
    }

    /// The letters of its reference, which say what it is (IEEE 315, clause 22, and ASME Y14.44).
    pub fn letters(&self) -> &str {
        let end = self.reference.find(|c: char| !c.is_ascii_alphabetic());
        &self.reference[..end.unwrap_or(self.reference.len())]
    }

    /// Whether it's no part but one of KiCad's own signs, such as a flag that says that a net has a supply.
    pub fn is_sign(&self) -> bool {
        self.reference.starts_with('#')
    }

    pub fn is_connector(&self) -> bool {
        self.id.starts_with("Connector") || matches!(self.letters(), "J" | "P" | "CN" | "X")
    }
}

/// What is drawn together under a title.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Group {
    pub name: Arc<str>,
    /// The title, by its place among the texts of the sheet. One without is written anew.
    pub title: Option<usize>,
}

/// Where a piece is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Origin {
    /// A place in [`Request::parts`](crate::Request::parts).
    New(usize),
    /// A symbol of the sheet that is drawn again, by its place among the symbols once it has come loose.
    Again(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct PiecePin {
    pub number: Arc<str>,
    /// A place in [`Circuit::nets`]. `None` for a pin that is joined to nothing.
    pub net: Option<usize>,
    /// Whether it gets a mark that says so.
    pub unused: bool,
}

/// What a net is to the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetKind {
    Signal,
    Supply,
    Ground,
}

/// Pins that belong together.
#[derive(Clone, Debug)]
pub(crate) struct Net {
    /// What it is called on the sheet, as people read it. One without a name has one ready for its labels.
    pub name: Arc<str>,
    pub kind: NetKind,
    pub flag: Flag,
    /// Whether somebody gave it this name.
    pub is_named: bool,
    /// Whether that name tells the reader more than the drawing does. Nothing makes room for one that doesn't where a
    /// wire joins the whole net.
    pub is_telling: bool,
    /// Whether only wires may join it, as a label would give it another name on the board.
    pub is_wired: bool,
    /// Further names of it that would go with what is drawn again.
    pub others: Vec<(Arc<str>, Flag)>,
    /// What of it is on the sheet already.
    pub islands: Vec<Island>,
}

/// What is joined already, on the sheet as it is without the pieces.
#[derive(Clone, Debug)]
pub(crate) struct Island {
    /// Whether it has the name of its net.
    pub has_name: bool,
    /// Places in [`ecad_nets::Nets::groups`]: what touches each other, joined by name from one to the next.
    pub groups: Vec<usize>,
}

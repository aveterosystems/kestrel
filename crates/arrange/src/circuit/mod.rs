//! The circuit to draw, taken from the schematic and the request.
//!
//! In reading order:
//! - `pieces`: the parts to draw, one piece for each unit.
//! - `loosen`: takes what is drawn again off the sheet, with the wires that only served it.
//! - `joins`: which pins belong together in the end, whatever is drawn. The proof goes by it too.
//! - `kinds`: which nets are supplies and which grounds, and the symbols they have.
//! - `names`: what each net is called on the sheet.
//! - `before` finds pins and parts by the names a request uses, `asking` joins what it asks for, `sets` makes nets of
//!   that, and `read` puts it together.

mod asking;
mod before;
mod joins;
mod kinds;
mod loosen;
mod names;
mod pieces;
mod read;
mod sets;

use std::sync::Arc;

use ecad_model::{PinDef, SymbolDef};

use crate::symbols::Flag;

pub(crate) use joins::{Joins, PinKey, Who};
pub(crate) use read::{Reading, read};

/// What is to be drawn on one use of a sheet.
#[derive(Clone, Debug)]
pub(crate) struct Circuit {
    pub pieces: Vec<Piece>,
    pub nets: Vec<Net>,
}

/// One unit of a part that is to be drawn.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub def: Arc<SymbolDef>,
    pub id: Arc<str>,
    pub origin: Origin,
    pub reference: Arc<str>,
    /// What its reference and its value show on the sheet. Empty when they are hidden.
    pub texts: [String; 2],
    pub unit: u32,
    pub body: u32,
    pub group: Option<Arc<str>>,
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
    /// Whether the name has to be on the sheet even if one wire joins all of it.
    pub is_named: bool,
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

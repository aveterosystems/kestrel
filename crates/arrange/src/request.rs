//! What is to be drawn: parts and what joins them, without a single coordinate.

use std::fmt;
use std::sync::Arc;

use ecad_edit::TitleLine;
use ecad_model::SymbolDef;

/// What to draw on one sheet. Everything may be left empty but the sheet: nets alone join parts that are there.
///
/// Pins are cut first, then parts are put on the sheet, and then nets are joined.
#[derive(Clone, Debug, Default)]
pub struct Request {
    /// A place in [`ecad_model::Schematic::sheets`].
    pub sheet: u32,
    pub parts: Vec<NewPart>,
    pub nets: Vec<Join>,
    /// Pins to mark as not connected.
    pub unused: Vec<Pin>,
    /// Parts on the sheet to draw again somewhere else, by their references. They stay joined to what they were.
    pub again: Vec<Arc<str>>,
    /// Pins to take off their nets. What only served them goes, and the rest stays joined. A part that is in the
    /// way of that is drawn again.
    pub cut: Vec<Pin>,
    /// What to write in the frame of a block below its parts, by the name of its group. It takes the place of the notes
    /// that are there, and an empty text only takes those away.
    pub notes: Vec<(Arc<str>, Arc<str>)>,
    /// Lines of the title block.
    pub title: Vec<(TitleLine, Arc<str>)>,
    /// The symbols that supplies may have, such as `power:GND` and `power:+3V3`. One with the name of the net is
    /// taken first, then any other ground for a ground and any other supply for a supply. Those the sheet has
    /// already are known.
    pub power: Vec<Arc<SymbolDef>>,
}

/// A part to put on the sheet, with all its units.
#[derive(Clone, Debug)]
pub struct NewPart {
    /// The symbol with its text, as [`ecad_edit::schematic::NewSymbol`] needs it.
    pub def: Arc<SymbolDef>,
    /// Its name with its library, such as `Device:R`.
    pub id: Arc<str>,
    /// What the nets call it, and its reference: `R5`. One with a question mark, such as `R?` or `R?2`, gets the
    /// next free number, which [`Drawing::references`](crate::Drawing::references) says.
    pub reference: Arc<str>,
    /// `None` keeps what the library says.
    pub value: Option<Arc<str>>,
    pub footprint: Option<Arc<str>>,
    /// More fields by name, which are not shown.
    pub fields: Vec<(Arc<str>, Arc<str>)>,
    /// The name of what it is a part of, such as `Supply`. It is written above what belongs to it.
    pub group: Option<Arc<str>>,
}

impl NewPart {
    /// A part as its library has it.
    pub fn new(def: Arc<SymbolDef>, reference: &str) -> Self {
        Self {
            id: def.id.clone(),
            def,
            reference: reference.into(),
            value: None,
            footprint: None,
            fields: Vec::new(),
            group: None,
        }
    }
}

/// Pins to join.
#[derive(Clone, Debug, Default)]
pub struct Join {
    /// What the net is called. One of that name on the sheet, or a supply of that name anywhere, is joined too.
    pub name: Option<Arc<str>>,
    /// Whether its name holds on all sheets, for a signal that goes on on another one.
    pub everywhere: bool,
    pub pins: Vec<Pin>,
}

impl Join {
    /// A net from pins written as `U1.3`.
    pub fn of(name: Option<&str>, pins: &[&str]) -> Self {
        Self {
            name: name.map(Into::into),
            everywhere: false,
            pins: pins.iter().map(|pin| Pin::read(pin)).collect(),
        }
    }
}

/// A pin by the reference of its part and its number. Several pins of one number are all meant.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pin {
    pub part: Arc<str>,
    pub number: Arc<str>,
}

impl Pin {
    /// A pin written as `U1.3`. Without a dot there is no number, and no part has such a pin.
    pub fn read(text: &str) -> Self {
        let (part, number) = text.split_once('.').unwrap_or((text, ""));
        Self {
            part: part.into(),
            number: number.into(),
        }
    }
}

impl fmt::Display for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.part, self.number)
    }
}

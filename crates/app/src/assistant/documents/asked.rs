//! Which document is meant by a part, a symbol or an address, and whether its address is one to go to unasked.

use ecad_documents::host;
use ecad_model::Symbol;
use ecad_nets::property;
use ecad_parts::{Family, Index};

use crate::{
    assistant::tools::Known,
    design::{Design, names::by_name},
};

/// What a document is called after its part.
pub(crate) const DATASHEET: &str = " datasheet";

/// A document that is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    /// What it is called: "TPS54202 datasheet", or the name of the file.
    pub name: String,
    /// What it is kept under: its address, or the name of the part.
    pub of: String,
    /// Where to get it.
    pub address: Option<String>,
    /// The address stands in the design or belongs to a maker, or a search of the web gave it. Any other could carry
    /// something of the design away, as the agent may have it from a text that was made to trick it.
    pub is_usual: bool,
}

impl Asked {
    fn new(name: String, address: Option<&str>, is_usual: bool) -> Self {
        let part = name.strip_suffix(DATASHEET).unwrap_or(&name);
        Self {
            of: address.unwrap_or(part).to_owned(),
            address: address.map(str::to_owned),
            is_usual,
            name,
        }
    }

    /// The name of the part, if it is the document of one.
    pub fn part(&self) -> Option<&str> {
        self.name.strip_suffix(DATASHEET)
    }

    /// The agent gave another address than the part names.
    pub fn is_elsewhere(&self) -> bool {
        self.address.as_ref().is_some_and(|address| *address != self.of)
    }
}

/// The datasheet of a part of a design: the one its symbol names, or else its footprint or the library. `None` if there
/// is no such part. Whether its address is usual is for the caller to say.
pub(crate) fn of_part(design: &Design, index: Option<&Index>, reference: &str) -> Option<Asked> {
    let symbol = design.symbol_of_part(reference);
    let footprint = || design.board.footprints.get(*design.facts.part_of.get(reference)?);
    let on_board = || {
        let field = footprint()?
            .properties
            .iter()
            .find(|field| &*field.name == "Datasheet")?;
        Some(&*field.value)
    };
    // Whoever drew it may have left that out.
    let in_library = || Some(&*index?.symbol(index?.find_symbol(&symbol?.id)?)?.1.datasheet);
    let value = match symbol {
        Some(symbol) => field(symbol, "Value"),
        None => Some(footprint()?.value()).filter(|value| !value.is_empty()),
    };
    let is_web = |address: &&str| host(address).is_some();
    let named = symbol.and_then(|symbol| field(symbol, "Datasheet")).filter(is_web);
    let address = named
        .or_else(|| on_board().filter(is_web))
        .or_else(|| in_library().filter(is_web));
    Some(Asked::new(
        format!("{}{DATASHEET}", value.unwrap_or(reference)),
        address,
        false,
    ))
}

/// Whether a part is one whose values hang on its datasheet: a chip, or whatever else names one but for the plainest
/// parts.
pub(crate) fn wants_datasheet(reference: &str, asked: &Asked) -> bool {
    match Family::of(reference) {
        Family::Chips => true,
        Family::Connectors
        | Family::Jumpers
        | Family::Resistors
        | Family::Capacitors
        | Family::TestPoints
        | Family::Holes => false,
        _ => asked.address.is_some(),
    }
}

impl Known {
    /// What document is meant by a reference such as U3, by the id of a symbol, or by a web address. An address beside
    /// it says where to get that document in place of the one it names.
    pub(in crate::assistant) fn document(&self, of: &str, address: Option<&str>) -> Result<Asked, String> {
        let of = of.trim();
        let asked = match address.map(str::trim).filter(|address| !address.is_empty()) {
            None => self.named_document(of)?,
            Some(address) if host(address).is_none() => return Err(format!("{address} isn't a web address.")),
            Some(address) => Asked {
                address: Some(address.to_owned()),
                ..self.named_document(of)?
            },
        };
        Ok(Asked {
            is_usual: asked.address.as_deref().is_some_and(|address| self.is_usual(address)),
            ..asked
        })
    }

    fn named_document(&self, of: &str) -> Result<Asked, String> {
        if host(of).is_some() {
            let file = of.split(['?', '#']).next().unwrap_or(of).trim_end_matches('/');
            let name = file.rsplit('/').next().unwrap_or(file).to_owned();
            return Ok(Asked::new(name, Some(of), false));
        }
        let index = &self.libraries.search().index;
        if let Some(asked) = of_part(self.design(), Some(index), of) {
            return Ok(asked);
        }
        let entry = index.find_symbol(of).and_then(|place| index.symbol(place));
        let (_, entry) = entry.ok_or_else(|| {
            format!(
                "There's no part or symbol {of}. Give a reference such as U3, the id of a symbol from find_parts, or the \
                 web address of a PDF."
            )
        })?;
        let address = Some(&*entry.datasheet).filter(|address| host(address).is_some());
        Ok(Asked::new(format!("{}{DATASHEET}", entry.name), address, false))
    }

    /// The parts whose values hang on a datasheet that wasn't read in this conversation: each document once, with the
    /// first part it belongs to.
    pub(in crate::assistant) fn unread(&self) -> Vec<(String, Asked)> {
        let index = &self.libraries.search().index;
        let mut parts: Vec<&str> = self.design().facts.symbols.keys().map(|name| &**name).collect();
        parts.sort_unstable_by(|a, b| by_name(a, b));
        let mut all: Vec<(String, Asked)> = vec![];
        for part in parts {
            let Some(asked) = of_part(self.design(), Some(index), part) else {
                continue;
            };
            let is_new = all.iter().all(|(_, other)| other.of != asked.of);
            if is_new && wants_datasheet(part, &asked) && !self.documents.is_read(&asked.of) {
                all.push((part.to_owned(), asked));
            }
        }
        all
    }

    /// Those of `unread` that an earlier state of the design doesn't have.
    pub(in crate::assistant) fn unread_beside(&self, before: &Known) -> Vec<String> {
        let index = &self.libraries.search().index;
        let is_new = |(part, asked): &(String, Asked)| {
            of_part(before.design(), Some(index), part).is_none_or(|was| was.of != asked.of)
        };
        let new = self.unread().into_iter().filter(is_new);
        new.map(|(part, _)| part).collect()
    }

    /// Whether an address says nothing by being asked: the design as the user has it names it, or a library, or it is on
    /// a server that KiCad's own libraries name, or a search gave it. What follows a question mark can say anything, or send on to anyone.
    fn is_usual(&self, address: &str) -> bool {
        if self.documents.was_found(address) {
            return true;
        }
        let sheets = &self.asked.schematic.sheets;
        let mut symbols = sheets.iter().flat_map(|sheet| sheet.symbols.iter());
        if symbols.any(|symbol| field(symbol, "Datasheet") == Some(address)) {
            return true;
        }
        let Some(server) = host(address) else { return false };
        self.libraries.search().index.symbols.iter().any(|library| {
            let is_kicads = library.path.starts_with(&self.kicad) && !address.contains('?');
            library.symbols.iter().any(|symbol| {
                *symbol.datasheet == *address
                    || (is_kicads
                        && symbol.datasheet.contains(&server)
                        && host(&symbol.datasheet).as_ref() == Some(&server))
            })
        })
    }
}

/// A field that says something.
fn field<'a>(symbol: &'a Symbol, name: &str) -> Option<&'a str> {
    let text = property(&symbol.properties, name)?.trim();
    (!text.is_empty() && text != "~").then_some(text)
}

//! Which document is meant by a part, a symbol or an address, and whether its address is one to go to unasked.

use ecad_documents::host;
use ecad_model::Symbol;
use ecad_nets::property;

use crate::assistant::tools::Known;

/// A document that is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::assistant) struct Asked {
    /// What it is called: "TPS54202 datasheet", or the name of the file.
    pub name: String,
    /// What it is kept under: its address, or the name of the part.
    pub of: String,
    pub address: Option<String>,
    /// The address stands in the design or belongs to a maker. Any other could carry something of the design away, as
    /// the agent may have it from a text that was made to trick it.
    pub is_usual: bool,
}

impl Known {
    /// What document is meant by a reference such as U3, by the id of a symbol, or by a web address.
    pub(in crate::assistant) fn document(&self, of: &str) -> Result<Asked, String> {
        let of = of.trim();
        if host(of).is_some() {
            let file = of.split(['?', '#']).next().unwrap_or(of).trim_end_matches('/');
            let name = file.rsplit('/').next().unwrap_or(file).to_owned();
            return Ok(self.asked(name, Some(of)));
        }
        let index = &self.libraries.search().index;
        let entry = |id: &str| index.symbol(index.find_symbol(id)?).map(|(_, entry)| entry);
        let (name, address) = match (self.symbol(of), entry(of)) {
            (Some(symbol), _) => {
                let own = field(symbol, "Datasheet");
                // Whoever drew it may have left that out.
                let address = own.or_else(|| Some(&*entry(&symbol.id)?.datasheet));
                (field(symbol, "Value").unwrap_or(of), address)
            }
            (None, Some(entry)) => (&*entry.name, Some(&*entry.datasheet)),
            (None, None) => {
                return Err(format!(
                    "There's no part or symbol {of}. Give a reference such as U3, the id of a symbol from find_parts, or \
                     the web address of a PDF."
                ));
            }
        };
        let address = address.filter(|address| host(address).is_some());
        Ok(self.asked(format!("{name} datasheet"), address))
    }

    fn asked(&self, name: String, address: Option<&str>) -> Asked {
        let part = name.strip_suffix(" datasheet").unwrap_or(&name);
        Asked {
            of: address.unwrap_or(part).to_owned(),
            address: address.map(str::to_owned),
            is_usual: address.is_some_and(|address| self.is_usual(address)),
            name,
        }
    }

    /// Whether an address says nothing by being asked: the design as the user has it names it, or a library, or it is on
    /// a server that KiCad's own libraries name. What follows a question mark can say anything, or send on to anyone.
    fn is_usual(&self, address: &str) -> bool {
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

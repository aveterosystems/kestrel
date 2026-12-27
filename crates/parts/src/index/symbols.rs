//! What the file of a symbol library says, without its drawings.

use std::collections::HashMap;
use std::path::Path;

use ecad_kicad::{Error, Node, Tree};

use super::{SymbolEntry, each_once};

/// Reads the entries of a library, in the order of the file, and says whether the file is whole.
pub(super) fn read_symbols(path: &Path) -> Result<(Vec<SymbolEntry>, bool), Error> {
    symbols_in(&Tree::read(path)?, path)
}

/// The same for the text of such a file, which would be at `path`.
pub(crate) fn symbols_in(tree: &Tree, path: &Path) -> Result<(Vec<SymbolEntry>, bool), Error> {
    if tree.root().head() != b"kicad_symbol_lib" {
        return Err(Error::WrongKind {
            path: path.to_owned(),
            wanted: "symbol library",
        });
    }
    let nodes: Vec<_> = tree.root().all("symbol").collect();
    let named = nodes.iter().filter_map(|node| Some((node.arg(0)?.text(), *node)));
    let by_name: HashMap<_, _> = named.collect();
    // A repair moves the text, so that places in it no longer fit the file.
    let is_whole = tree.repairs().is_empty();
    let entries = nodes.iter().map(|node| {
        let mut chain = vec![*node];
        while let Some(above) = chain[chain.len() - 1].get("extends").and_then(|e| e.arg(0)) {
            match by_name.get(&above.text()) {
                Some(base) if chain.iter().all(|seen| seen.id() != base.id()) => chain.push(*base),
                _ => break,
            }
        }
        chain.reverse();
        let mut symbol = entry(&chain);
        if is_whole {
            symbol.spans = chain.iter().map(|node| node.span()).collect();
        }
        symbol
    });
    Ok((entries.filter(|symbol| !symbol.name.is_empty()).collect(), is_whole))
}

/// The last of the chain is the symbol itself, and those before it are what it extends.
fn entry(chain: &[Node]) -> SymbolEntry {
    let mut symbol = SymbolEntry::default();
    for node in chain {
        symbol.name = node
            .arg(0)
            .map(|name| name.text().replace("{slash}", "/"))
            .unwrap_or_default()
            .into();
        symbol.is_power |= node.has("power") || node.get("power").is_some();
        for property in node.all("property") {
            read_property(property, &mut symbol);
        }
    }
    symbol.pins = chain.first().map(|base| pins(*base)).unwrap_or_default();
    symbol
}

fn read_property(property: Node, symbol: &mut SymbolEntry) {
    let mut words = property.args().filter(|word| !word.is_list()).map(|word| word.text());
    let (Some(name), Some(mut value)) = (words.next(), words.next()) else {
        return;
    };
    // Files of KiCad 9 and later may say `private` before the name.
    let name = if name == "private" {
        std::mem::replace(&mut value, words.next().unwrap_or_default())
    } else {
        name
    };
    let field = match &*name {
        "Reference" => &mut symbol.reference,
        "Footprint" => &mut symbol.footprint,
        "Datasheet" => &mut symbol.datasheet,
        "Description" | "ki_description" => &mut symbol.description,
        "ki_keywords" => &mut symbol.keywords,
        "ki_fp_filters" => &mut symbol.filters,
        _ => return,
    };
    // What a symbol leaves empty comes from the one it extends.
    if !matches!(&*value, "" | "~") {
        *field = value.trim().into();
    }
}

fn pins(symbol: Node) -> Box<str> {
    let units = symbol.all("symbol").chain([symbol]);
    let numbers = units.flat_map(|unit| unit.all("pin").collect::<Vec<_>>());
    let numbers = numbers.filter_map(|pin| Some(pin.get("number")?.arg(0)?.text().into_owned()));
    each_once(numbers.flat_map(|number| ecad_nets::stacked(&number).unwrap_or_else(|| vec![number])))
}

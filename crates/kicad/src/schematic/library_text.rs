//! The text of a symbol in a library, for putting it into a sheet.
//!
//! How a symbol takes over from the one it extends is ported from `LIB_SYMBOL::Flatten` in KiCad's
//! `eeschema/lib_symbol.cpp`. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{SymbolDef, Written};

use super::library::LoadedSymbols;
use super::reader::{STANDARD_PROPERTIES, words_of};
use crate::{Error, Node, Tree};

const NO_SYMBOL: Error = Error::Edit("that symbol isn't in the library");

impl LoadedSymbols {
    /// The symbol at place `n` with its text, which is what a sheet takes in when the symbol is placed. One that
    /// extends another has all of that one in it, as sheets cannot hold such a pair.
    pub fn with_text(&self, n: usize) -> Result<SymbolDef, Error> {
        let library = self.tree.root();
        let node = library.all("symbol").nth(n).ok_or(NO_SYMBOL)?;
        let mut chain = vec![node];
        while let Some(above) = chain[chain.len() - 1].get("extends").and_then(|e| e.arg(0)) {
            let named = |s: &Node| s.arg(0).is_some_and(|name| name.text() == above.text());
            let base = library.all("symbol").find(named).ok_or(NO_SYMBOL)?;
            if chain.iter().any(|seen| seen.id() == base.id()) {
                return Err(Error::Edit("the symbol extends itself"));
            }
            chain.push(base);
        }
        let mut rest = chain.into_iter().rev();
        let mut whole = text_of(&self.tree, rest.next().ok_or(NO_SYMBOL)?);
        for own in rest {
            whole = extended(&whole, &self.tree, own)?;
        }
        Ok(SymbolDef {
            written: Some(Written {
                text: whole.into(),
                version: self.tree.version(),
            }),
            ..self.symbols.get(n).ok_or(NO_SYMBOL)?.clone()
        })
    }
}

/// The text of a symbol that stands on its own.
pub(super) fn written(tree: &Tree, node: Node) -> Option<Written> {
    let alone = node.get("extends").is_none();
    alone.then(|| Written {
        text: text_of(tree, node).into(),
        version: tree.version(),
    })
}

fn text_of(tree: &Tree, node: Node) -> String {
    String::from_utf8_lossy(&tree.text[node.span()]).into_owned()
}

/// `base` with the properties of `own` where it has something to say.
fn extended(base: &str, library: &Tree, own: Node) -> Result<String, Error> {
    let old = Tree::parse(base.as_bytes().to_vec())?;
    let mut tree = old.clone();
    let said = |property: Node| {
        let mut words = words_of(property).map(|w| w.text().into_owned());
        (words.next().unwrap_or_default(), words.next().unwrap_or_default())
    };
    let last = old.root().all("property").last();
    for property in own.all("property") {
        let (name, value) = said(property);
        let is_standard = STANDARD_PROPERTIES.iter().any(|s| s.eq_ignore_ascii_case(&name));
        match old
            .root()
            .all("property")
            .find(|p| said(*p).0.eq_ignore_ascii_case(&name))
        {
            Some(_) if is_standard && matches!(&*value, "" | "~") => {}
            Some(inherited) => tree.replace(inherited.id(), &text_of(library, property))?,
            None => {
                let place = last.or_else(|| old.root().arg(0));
                tree.insert(old.root().id(), place.map(Node::id), &text_of(library, property))?;
            }
        }
    }
    Ok(String::from_utf8_lossy(&tree.to_bytes()).into_owned())
}

//! The drawings of its symbols that a sheet holds.

use std::collections::BTreeSet;

use ecad_model::{Sheet, Written};

use super::UNSAVED;
use super::sheet::SheetWriter;
use super::uses::plain;
use super::words::Words;
use crate::schematic::{STANDARD_PROPERTIES, with_slashes, words_of};
use crate::values::{first_text, new_overbars};
use crate::{Error, Node, Tree, quote};

/// The places of the drawings that symbols use.
fn used(sheet: &Sheet) -> BTreeSet<usize> {
    sheet.symbols.iter().filter_map(|s| plain(sheet, s.def)).collect()
}

/// Adds the drawings that symbols use now, and takes out those that nothing uses any more, as KiCad does.
pub(super) fn change(writer: &SheetWriter, tree: &mut Tree) -> Result<(), Error> {
    let (old, new) = (writer.old, writer.new);
    let (was, is) = (used(old), used(new));
    if was == is {
        return Ok(());
    }
    let list = writer.tree.root().get("lib_symbols").ok_or(UNSAVED)?;
    for &gone in was.difference(&is) {
        let id = &old.library.get(gone).ok_or(UNSAVED)?.id;
        for node in list.all("symbol").filter(|n| with_slashes(&first_text(*n)) == *id) {
            tree.remove(node.id())?;
        }
    }
    for &added in is.iter().filter(|n| **n >= old.library.len()) {
        let def = &new.library.get(added).ok_or(UNSAVED)?;
        let written = def.written.as_ref();
        let written = written.ok_or(Error::Edit("the drawing of a new symbol is not known"))?;
        tree.insert(list.id(), None, &writer.words.adapted(written, &def.id)?)?;
    }
    Ok(())
}

/// Settings that older versions do not know, with the version that brought each. Without them everything is as it
/// was before there was a choice.
const NEWER: [(&str, u32); 9] = [
    ("exclude_from_sim", 20230409),
    ("embedded_fonts", 20240620),
    ("embedded_files", 20240620),
    ("duplicate_pin_numbers_are_jumpers", 20250324),
    ("jumper_pin_groups", 20250324),
    ("in_pos_files", 20251028),
    ("show_name", 20251028),
    ("do_not_autoplace", 20251028),
    ("unit_name", 20220914),
];

impl Words {
    /// The text of a symbol under the name `id`, in the words of this version, which may be another than its own.
    pub(super) fn adapted(self, written: &Written, id: &str) -> Result<String, Error> {
        let symbol = Tree::parse(written.text.as_bytes().to_vec())?;
        let mut tree = symbol.clone();
        let root = symbol.root();
        tree.replace(root.arg(0).ok_or(UNSAVED)?.id(), &quote(id))?;
        let short = id.rsplit(':').next().unwrap_or(id);
        for name in root.all("symbol").filter_map(|unit| unit.arg(0)) {
            let old = name.text();
            let mut numbers = old.rsplitn(3, '_');
            let (body, unit) = (numbers.next().unwrap_or("1"), numbers.next().unwrap_or("0"));
            tree.replace(name.id(), &quote(&format!("{short}_{unit}_{body}")))?;
        }
        let lists: Vec<Node> = (0..).map_while(|id| symbol.node(id)).filter(|n| n.is_list()).collect();
        for &node in &lists {
            self.adapt_text(&mut tree, node, written.version)?;
            if self.version < written.version {
                self.adapt_older(&mut tree, node)?;
            }
        }
        String::from_utf8(tree.to_bytes().into_owned()).map_err(|_| UNSAVED)
    }

    /// Nothing at all and overbars are written in other ways in older files.
    fn adapt_text(self, tree: &mut Tree, node: Node, from: u32) -> Result<(), Error> {
        let (said, has_bars) = match node.head() {
            b"name" | b"number" => (node.arg(0), true),
            b"property" => {
                let mut words = words_of(node);
                let name = words.next().map(|n| n.text().into_owned()).unwrap_or_default();
                (words.next(), name == STANDARD_PROPERTIES[1])
            }
            _ => return Ok(()),
        };
        let Some(said) = said else { return Ok(()) };
        let mut text = said.text().into_owned();
        if from < 20250318 && text == "~" {
            text.clear();
        }
        if from < 20210606 && has_bars {
            text = new_overbars(&text);
        }
        let text = quote(&self.value(&text));
        if text.as_bytes() == said.raw() {
            Ok(())
        } else {
            tree.replace(said.id(), &text)
        }
    }

    /// Leaves out what this older version does not know, and what is now said in another place goes there.
    fn adapt_older(self, tree: &mut Tree, node: Node) -> Result<(), Error> {
        for (name, since) in NEWER {
            if self.version < since && node.head() == name.as_bytes() {
                return tree.remove(node.id());
            }
        }
        match node.head() {
            b"property" if !self.hides_in_field() => {
                let hidden = node.get("hide").is_some_and(Node::is_on);
                let Some((hide, effects)) = node.get("hide").zip(node.get("effects")) else {
                    return Ok(());
                };
                tree.remove(hide.id())?;
                if hidden {
                    tree.insert(effects.id(), None, self.hide())
                } else {
                    Ok(())
                }
            }
            b"power" if self.version < 20250227 => match node.arg(0) {
                Some(word) => tree.remove(word.id()),
                None => Ok(()),
            },
            _ => Ok(()),
        }
    }
}

//! Everything on the board that says which layers it is on.

use std::collections::HashSet;

use super::Renamed;
use crate::tree::Edit;
use crate::write::{groups, names::alike};
use crate::{Error, Node, Tree, quote};

/// The changes to all items of the file, so that each is on the layer it was on under its new name. What was on a
/// layer that goes is taken out.
pub(super) fn edits(tree: &Tree, names: &Renamed) -> Result<Vec<Edit>, Error> {
    let mut work = Work {
        tree,
        names,
        edits: vec![],
        gone: HashSet::new(),
    };
    let root = tree.root();
    for item in root.args().filter(|n| !matches!(n.head(), b"layers" | b"setup")) {
        work.item(item, root)?;
    }
    if !work.gone.is_empty() {
        work.leave_groups(root);
    }
    Ok(work.edits)
}

struct Work<'a> {
    tree: &'a Tree,
    names: &'a Renamed<'a>,
    edits: Vec<Edit>,
    /// What groups call the items that are taken out.
    gone: HashSet<String>,
}

/// What becomes of the item that a list of layers belongs to.
#[derive(PartialEq)]
enum Fate {
    Stays,
    /// It has no layer left.
    Goes,
}

impl<'a> Work<'a> {
    fn item(&mut self, item: Node<'a>, parent: Node<'a>) -> Result<(), Error> {
        if !item.is_list() {
            return Ok(());
        }
        // Its own layer comes before what is in it, as that need not be looked at when the whole goes.
        for list in item.args() {
            if self.layers(list, item)? == Fate::Goes {
                return self.take_out(item, parent);
            }
        }
        item.args().try_for_each(|inner| self.item(inner, item))
    }

    /// Renames the layers in a list of them. Any other list stays as it is.
    fn layers(&mut self, list: Node<'a>, item: Node<'a>) -> Result<Fate, Error> {
        match list.head() {
            b"layer" => self.layer(list, item),
            b"layers" => self.layer_list(list, item),
            // These may well be empty.
            b"zone_layer_connections" | b"private_layers" => self.rename(list).map(|_| Fate::Stays),
            _ => Ok(Fate::Stays),
        }
    }

    fn layer(&mut self, list: Node<'a>, item: Node<'a>) -> Result<Fate, Error> {
        // One with more in it says what a pad or via is like on that layer, or that a part needs it.
        let is_part_of = list.args().any(Node::is_list) || item.head() == b"stackup";
        if !is_part_of {
            let is_left = self.rename(list)? > 0;
            return Ok(if is_left { Fate::Stays } else { Fate::Goes });
        }
        let Some(name) = list.arg(0) else {
            return Ok(Fate::Stays);
        };
        match self.names.now(&name.text()) {
            Some(new) => self.rename_word(name, new),
            None => self.edits.push(self.tree.removal(list)),
        }
        Ok(Fate::Stays)
    }

    fn layer_list(&mut self, list: Node<'a>, item: Node<'a>) -> Result<Fate, Error> {
        if item.head() == b"zone" && item.get("keepout").is_none() {
            self.spell_out(list);
        }
        let before = list.args().count();
        let left = self.rename(list)?;
        // Which layers a hole joins cannot be guessed.
        if matches!(item.head(), b"via" | b"backdrill" | b"tertiary_drill") && left < before {
            return Err(Error::Edit("a hole starts or ends on a layer that is to go"));
        }
        Ok(if left > 0 || before == 0 {
            Fate::Stays
        } else {
            Fate::Goes
        })
    }

    /// Copper that is poured on all layers does not go on to new ones by itself, where it might not be wanted.
    fn spell_out(&mut self, list: Node<'a>) {
        for all in list.args().filter(|word| word.text() == "*.Cu") {
            let names: Vec<String> = self.names.kept.iter().map(|name| quote(name)).collect();
            self.edits.push(Edit {
                range: all.span(),
                text: names.join(" "),
            });
        }
    }

    /// Gives the layers of a list their new names. Says how many are left.
    fn rename(&mut self, list: Node<'a>) -> Result<usize, Error> {
        let mut left = 0;
        for word in list.args().filter(|word| !word.is_list()) {
            match self.names.now(&word.text()) {
                Some(new) => {
                    self.rename_word(word, new);
                    left += 1;
                }
                None => self.edits.push(self.tree.removal(word)),
            }
        }
        Ok(left)
    }

    fn rename_word(&mut self, word: Node<'a>, new: &str) {
        if word.text() != new {
            self.edits.push(Edit {
                range: word.span(),
                text: alike(word, new),
            });
        }
    }

    fn take_out(&mut self, item: Node<'a>, parent: Node<'a>) -> Result<(), Error> {
        let needs_it = match item.head() {
            b"footprint" | b"pad" => true,
            // Every part has these, also where they are not shown.
            b"property" | b"fp_text" => parent.head() == b"footprint",
            _ => false,
        };
        if needs_it {
            return Err(Error::Edit(
                "a part has a pad or text that is only on a layer that is to go",
            ));
        }
        // Its layers may have been changed already.
        let start = item.span().start;
        while self.edits.last().is_some_and(|edit| edit.range.start >= start) {
            self.edits.pop();
        }
        self.edits.push(self.tree.removal(item));
        self.gone.extend(groups::name(item));
        Ok(())
    }

    /// Takes what is gone out of the groups, on the board and in parts, and then the groups with nothing left in them.
    fn leave_groups(&mut self, root: Node<'a>) {
        let parts = root.all("footprint").flat_map(Node::args);
        let groups: Vec<Node> = root.args().chain(parts).filter(groups::is_group).collect();
        loop {
            let is_left = |member: Node| !self.gone.contains(&*member.text());
            let is_empty = |group: &&Node| {
                let mut members = groups::members(**group).peekable();
                members.peek().is_some() && !members.any(is_left)
            };
            let known = self.gone.len();
            let empty: Vec<String> = groups
                .iter()
                .filter(is_empty)
                .filter_map(|g| groups::name(*g))
                .collect();
            self.gone.extend(empty);
            if self.gone.len() == known {
                break;
            }
        }
        for group in groups {
            if groups::name(group).is_some_and(|name| self.gone.contains(&name)) {
                self.drop_group(group);
                continue;
            }
            let gone = groups::members(group).filter(|member| self.gone.contains(&*member.text()));
            self.edits.extend(gone.map(|member| self.tree.removal(member)));
        }
    }

    fn drop_group(&mut self, group: Node<'a>) {
        let removal = self.tree.removal(group);
        self.edits
            .retain(|e| e.range.start < removal.range.start || e.range.end > removal.range.end);
        self.edits.push(removal);
    }
}

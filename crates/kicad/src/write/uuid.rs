//! Names for new items.

use std::collections::HashMap;
use std::collections::hash_map::{DefaultHasher, RandomState};
use std::hash::{BuildHasher, Hash, Hasher};

use super::names::alike;
use super::{UNSAVED, Writer};
use crate::{Error, Node, Tree};

/// Makes uuids from the file and an item's number, so that saving a board twice gives the same names.
#[derive(Clone, Copy)]
pub(super) struct Uuids {
    file: u64,
}

impl Uuids {
    pub fn of(tree: &Tree) -> Self {
        let mut hasher = DefaultHasher::new();
        // The ends change with every save by KiCad, as new items go there, and hashing all of it is slow.
        let part = tree.text.len().min(1 << 16);
        (
            tree.text.len(),
            &tree.text[..part],
            &tree.text[tree.text.len() - part..],
        )
            .hash(&mut hasher);
        Self { file: hasher.finish() }
    }

    /// For a file that starts empty, which would have the names of every other one.
    pub fn random() -> Self {
        Self {
            file: RandomState::new().hash_one(std::time::SystemTime::now()),
        }
    }

    /// The name of the thing numbered `n` in the item with the number `src`.
    pub fn make(&self, src: u32, n: u32) -> String {
        let half = |which: u8| {
            let mut hasher = DefaultHasher::new();
            (self.file, src, n, which).hash(&mut hasher);
            hasher.finish()
        };
        // Marked as a random one, which is what KiCad makes.
        let (a, b) = (half(0) & !0xf000 | 0x4000, half(1) & !(3 << 62) | 1 << 63);
        uuid_text(u128::from(a) << 64 | u128::from(b))
    }
}

pub(super) fn uuid_text(uuid: u128) -> String {
    let digits = format!("{uuid:032x}");
    [
        &digits[..8],
        &digits[8..12],
        &digits[12..16],
        &digits[16..20],
        &digits[20..],
    ]
    .join("-")
}

/// The number that a uuid stands for, or 0.
pub(crate) fn uuid_number(text: &str) -> u128 {
    let digits: String = text.chars().filter(|&c| c != '-').collect();
    u128::from_str_radix(&digits, 16).unwrap_or(0)
}

impl Writer<'_> {
    /// Gives a copy names of its own, for the item and everything in it. `text` is the copy as it is so far, and
    /// `own` the name of the item if it has one already.
    ///
    /// shortcut: a zone on the board has a name of its own already, and one in a part does not, give it one
    /// once a copied part with zones of the same priority as others has to be filled in KiCad's order.
    pub fn rename(&self, text: String, src: u32, own: Option<String>) -> Result<String, Error> {
        self.uuids.rename(text, src, own.as_deref())
    }
}

impl Uuids {
    /// Gives a copy and everything in it new names. `own` is the one for the item itself, if it has one already.
    pub fn rename(&self, text: String, src: u32, own: Option<&str>) -> Result<String, Error> {
        let copy = Tree::parse(text.into_bytes())?;
        let mut renamed = copy.clone();
        let mut names: HashMap<String, String> = HashMap::new();
        let named = copy.root().args().find(|n| matches!(n.head(), b"uuid" | b"tstamp"));
        let old = named.and_then(|n| n.arg(0));
        if let Some((old, own)) = old.zip(own) {
            names.insert(old.text().into_owned(), own.to_owned());
        }
        let nodes = || (0..).map_while(|id| copy.node(id)).filter(|n| n.is_list());
        for word in nodes()
            .filter(|n| matches!(n.head(), b"uuid" | b"tstamp"))
            .filter_map(|n| n.arg(0))
        {
            let count = names.len() as u32;
            let new = names.entry(word.text().into_owned());
            let new = new.or_insert_with(|| self.make(src, count));
            renamed.replace(word.id(), &alike(word, new))?;
        }
        // Groups in a part speak of its insides by name.
        for member in nodes().filter(|n| n.head() == b"members").flat_map(Node::args) {
            if let Some(new) = names.get(&*member.text()) {
                renamed.replace(member.id(), &alike(member, new))?;
            }
        }
        String::from_utf8(renamed.to_bytes().into_owned()).map_err(|_| UNSAVED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_random_uuids_that_do_not_repeat() {
        let uuids = Uuids::of(&Tree::parse(b"(kicad_pcb)".to_vec()).unwrap());
        let (a, b) = (uuids.make(1, 0), uuids.make(1, 1));
        assert_ne!(a, b);
        assert_eq!(a, uuids.make(1, 0));
        let parts: Vec<_> = a.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert!(&a[14..15] == "4" && "89ab".contains(&a[19..20]), "{a}");
    }
}

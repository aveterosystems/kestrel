//! Where new items go in the file: after the others of their kind, in the order KiCad has the kinds in.

use super::Writer;
use crate::layout::prettify;
use crate::{Error, Node, Tree};

/// Where a list with this first word stands among the others in a file.
pub(super) fn rank(head: &[u8]) -> u8 {
    match head {
        b"version" | b"generator" | b"generator_version" | b"host" | b"general" | b"paper" | b"page"
        | b"title_block" | b"layers" | b"setup" | b"property" | b"variants" | b"net" | b"net_class" => 0,
        b"footprint" | b"module" => 1,
        b"image" | b"barcode" | b"point" | b"dimension" | b"target" | b"table" => 2,
        _ if head.starts_with(b"gr_") => 2,
        b"segment" | b"arc" | b"via" => 3,
        b"zone" => 4,
        b"group" => 5,
        b"generated" => 6,
        _ => 7,
    }
}

impl Writer<'_> {
    /// Adds the texts of new items, each with the rank of its kind.
    pub fn insert(&self, tree: &mut Tree, added: Vec<(u8, String)>) -> Result<(), Error> {
        insert(self.tree, tree, added, rank)
    }
}

/// Adds the texts of new items to `tree`, which is `file` with edits. Each has a rank, and `rank` gives that of
/// a list with this first word.
pub(super) fn insert(
    file: &Tree,
    tree: &mut Tree,
    mut added: Vec<(u8, String)>,
    rank: impl Fn(&[u8]) -> u8,
) -> Result<(), Error> {
    added.sort_by_key(|(rank, _)| *rank);
    let layout = Layout::of(file);
    for new in added.chunk_by(|a, b| a.0 == b.0) {
        // Numbers and versions stand alone, so only lists count.
        let before = |n: &Node| n.is_list() && rank(n.head()) <= new[0].0;
        let last = file.root().args().filter(before).last();
        let at = last.or_else(|| file.root().children().next());
        let at = at
            .ok_or(Error::Edit("the file is missing the list to add to"))?
            .span()
            .end;
        let lines: String = new.iter().map(|(_, text)| layout.line(text)).collect();
        tree.edit(at..at, lines)?;
    }
    Ok(())
}

/// How the file is laid out.
pub(super) struct Layout {
    pub newline: &'static str,
    /// What stands before an item.
    indent: String,
    pub tabs: bool,
}

impl Layout {
    pub fn of(tree: &Tree) -> Self {
        let text = &tree.text;
        let end = text.iter().position(|&b| b == b'\n');
        let newline = if end.is_some_and(|n| n > 0 && text[n - 1] == b'\r') {
            "\r\n"
        } else {
            "\n"
        };
        // The version is always there, and always the first thing in the file.
        let first = tree.root().args().find(|n| n.is_list()).map_or(0, |n| n.span().start);
        let line = text[..first]
            .iter()
            .rposition(|&b| b == b'\n')
            .map(|n| &text[n + 1..first]);
        let blank = line.filter(|l| l.iter().all(|b| matches!(b, b' ' | b'\t')));
        let indent = blank.map_or("  ".into(), |l| String::from_utf8_lossy(l).into_owned());
        Self {
            newline,
            tabs: indent.starts_with('\t'),
            indent,
        }
    }

    /// An item on a line of its own.
    fn line(&self, text: &str) -> String {
        format!("{}{}{}", self.newline, self.indent, self.item(text))
    }

    /// An item laid out as the file is. A copy has its layout already, and a new item is on one line.
    pub fn item(&self, text: &str) -> String {
        if self.tabs && !text.contains('\n') {
            prettify(text, 1).replace('\n', self.newline)
        } else {
            text.into()
        }
    }
}

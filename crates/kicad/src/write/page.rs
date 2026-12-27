//! The size of the page and the title block, of a board or a sheet.
//!
//! The words and their order are ported from KiCad's common/title_block.cpp and common/page_info.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::Title;

use crate::{Error, Node, Tree, quote};

/// What stands before the page in a file, the last of it first.
const BEFORE: [&str; 5] = ["general", "uuid", "generator_version", "generator", "version"];

/// Writes what changed into `tree`, which was `file` before any edit.
pub(super) fn change(file: &Tree, tree: &mut Tree, old: &Title, new: &Title) -> Result<(), Error> {
    let root = file.root();
    let size = root.get("paper").or_else(|| {
        // Files used to have this word for it, and some later ones have it for something else.
        root.get("page").filter(|_| file.version() <= 20200506)
    });
    let before = || BEFORE.iter().find_map(|word| root.get(word));
    if old.paper != new.paper {
        match size {
            Some(node) => tree.replace(node.id(), &paper(&new.paper))?,
            None => tree.insert(root.id(), before().map(Node::id), &paper(&new.paper))?,
        }
    }
    let (old, new) = (lines(old), lines(new));
    if old == new {
        return Ok(());
    }
    let Some(block) = root.get("title_block") else {
        let said = lines_in_file(&new).collect::<Vec<_>>().join(" ");
        let place = size.or_else(before).map(Node::id);
        return tree.insert(root.id(), place, &format!("(title_block {said})"));
    };
    let is_known = |node: Node| new.iter().any(|(word, _)| is_line(node, word));
    if new.iter().all(|(_, text)| text.is_empty()) && block.args().all(is_known) {
        return tree.remove(block.id());
    }
    let mut place = block.children().next().map(Node::id);
    for ((word, old), (_, new)) in old.iter().zip(&new) {
        let node = block.args().find(|&node| is_line(node, word));
        match node {
            _ if old == new => {}
            Some(node) if new.is_empty() => tree.remove(node.id())?,
            Some(node) => tree.replace(node.id(), &line(word, new))?,
            None => tree.insert(block.id(), place, &line(word, new))?,
        }
        place = node.map(Node::id).or(place);
    }
    Ok(())
}

/// The size as KiCad writes it, with quotes round the name alone.
pub(super) fn paper(text: &str) -> String {
    let mut words = text.split(' ');
    let size = quote(words.next().filter(|w| !w.is_empty()).unwrap_or("A4"));
    let rest: String = words.map(|w| format!(" {w}")).collect();
    format!("(paper {size}{rest})")
}

/// The words for each line and what it says, in the order of a file.
fn lines(title: &Title) -> Vec<(String, &str)> {
    let first = [
        ("title", &title.title),
        ("date", &title.date),
        ("rev", &title.revision),
        ("company", &title.company),
    ];
    let comment = |n: usize| title.comments.get(n - 1).map_or("", |line| &**line);
    let first = first.map(|(word, text)| (word.to_owned(), &**text));
    first
        .into_iter()
        .chain((1..=9).map(|n| (format!("comment {n}"), comment(n))))
        .collect()
}

fn lines_in_file<'a>(lines: &'a [(String, &str)]) -> impl Iterator<Item = String> + 'a {
    lines
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(word, text)| line(word, text))
}

fn line(word: &str, text: &str) -> String {
    format!("({word} {})", quote(text))
}

/// Whether something in a title block is the line with these words before what it says.
fn is_line(node: Node, word: &str) -> bool {
    match word.split_once(' ') {
        Some((word, number)) => {
            node.head() == word.as_bytes() && node.arg(0).is_some_and(|n| n.raw() == number.as_bytes())
        }
        None => node.head() == word.as_bytes(),
    }
}

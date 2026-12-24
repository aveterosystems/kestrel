//! The title block and the paper.

use std::sync::Arc;

use ecad_model::Title;

use super::{first_text, shared_text};
use crate::Node;
use crate::notes::Notes;

/// Fills in what a title block says. The paper stands elsewhere in the file.
pub(crate) fn read_title<'a>(node: Node<'a>, title: &mut Title, notes: &mut Notes<'a>) {
    for word in node.args() {
        match word.head() {
            b"title" => title.title = first_text(word),
            b"date" => title.date = first_text(word),
            b"rev" => title.revision = first_text(word),
            b"company" => title.company = first_text(word),
            b"comment" => {
                // Nine lines, and an empty one may be missing.
                let line = word.arg(0).and_then(Node::integer).unwrap_or(0);
                if (1..=9).contains(&line) {
                    let line = line as usize;
                    title.comments.resize(title.comments.len().max(line), "".into());
                    title.comments[line - 1] = word.arg(1).map(shared_text).unwrap_or_default();
                }
            }
            _ => notes.unknown(word),
        }
    }
}

/// `A4`, `A4 portrait` or `User 200 100`.
pub(crate) fn paper(node: Node) -> Arc<str> {
    let words: Vec<_> = node.args().map(Node::text).collect();
    words.join(" ").into()
}

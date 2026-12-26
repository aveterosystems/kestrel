//! The board's items, copied for one place in the panel: moved, with the nets and ids of that copy.
//!
//! Positions in a board file are on the board, except inside a footprint, where they are from the footprint's own
//! place. Zones are the exception there too: a footprint's zones are written on the board.

use std::ops::Range;

use ecad_kicad::{Node, length, quote};
use ecad_model::Point;

use crate::rename::{Names, is_uuid};

/// Words that hold a place: the two numbers after them are x and y.
const PLACES: [&[u8]; 6] = [b"at", b"start", b"end", b"mid", b"center", b"xy"];

/// The text of an item of the board, moved by `by`, with the names of the copy.
pub(crate) fn copy(item: Node, by: Point, names: &Names) -> String {
    let mut edits = vec![];
    changes(item, true, by, names, &mut edits);
    let start = item.span().start;
    let source = item.source();
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(&String::from_utf8_lossy(&source[at..range.start - start]));
        out.push_str(&text);
        at = range.end - start;
    }
    out.push_str(&String::from_utf8_lossy(&source[at..]));
    out
}

/// What to write in place of which bytes, in file order. `on_board` says that places here are on the board.
fn changes(node: Node, on_board: bool, by: Point, names: &Names, out: &mut Vec<(Range<usize>, String)>) {
    if !node.is_list() {
        let raw = String::from_utf8_lossy(node.raw());
        let word = raw.trim_matches('"');
        if is_uuid(word) {
            out.push((node.span(), raw.replace(word, &names.uuid(word))));
        }
        return;
    }
    let head = node.head();
    if PLACES.contains(&head) {
        if on_board {
            moved(node, by, out);
        }
        return;
    }
    match head {
        b"net" => return renamed_net(node, names, out),
        b"net_name" => {
            if let Some(name) = node.arg(0) {
                out.push((name.span(), quote(&names.net(&name.text()))));
            }
            return;
        }
        _ => {}
    }
    let is_footprint = head == b"footprint";
    for child in node.children().skip(1) {
        let inside = !is_footprint || child.head() == b"at" || child.head() == b"zone";
        changes(child, on_board && inside, by, names, out);
    }
}

/// The x and y of a place, moved.
fn moved(node: Node, by: Point, out: &mut Vec<(Range<usize>, String)>) {
    let (Some(x), Some(y)) = (node.arg(0), node.arg(1)) else {
        return;
    };
    let (Some(at_x), Some(at_y)) = (x.length(), y.length()) else {
        return;
    };
    out.push((x.span(), length(at_x + by.x)));
    out.push((y.span(), length(at_y + by.y)));
}

/// `(net 3)`, `(net 3 "GND")` or `(net "GND")`, for this copy.
fn renamed_net(node: Node, names: &Names, out: &mut Vec<(Range<usize>, String)>) {
    for arg in node.args() {
        if arg.is_list() {
            continue;
        }
        let is_quoted = arg.raw().first() == Some(&b'"');
        match arg.integer().filter(|_| !is_quoted) {
            Some(number) => out.push((arg.span(), names.number(number).to_string())),
            None => out.push((arg.span(), quote(&names.net(&arg.text())))),
        }
    }
}

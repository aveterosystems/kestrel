//! Values that boards, sheets and symbol libraries write the same way.
//!
//! - this file: texts, lengths, numbers and points
//! - [`outlines`]: arcs and the corners of outlines
//! - [`strokes`]: how a line is drawn, and colours
//! - [`text_style`]: how a text is drawn, and its overbars
//! - [`title_block`]: the title block and the paper
//! - [`table_rules`]: the lines of a table

mod outlines;
mod strokes;
mod table_rules;
mod text_style;
mod title_block;

use std::sync::Arc;

use ecad_model::{Nm, Point};

use crate::Node;

pub(crate) use outlines::{CURVE_TOLERANCE, points};
pub(crate) use strokes::{Stroke, colour, stroke};
pub(crate) use table_rules::{cell_span, column_count, table_looks, table_rules};
pub(crate) use text_style::{Effects, effects, new_overbars};
pub(crate) use title_block::{paper, read_title};

/// A word or string as the model keeps it.
pub(crate) fn shared_text(node: Node) -> Arc<str> {
    node.text().into()
}

/// The first value of a list as text, or nothing.
pub(crate) fn first_text(node: Node) -> Arc<str> {
    node.arg(0).map(shared_text).unwrap_or_default()
}

/// The first value of a list as written, quotes and all, or nothing.
pub(crate) fn first_raw(node: Node<'_>) -> &[u8] {
    raw_arg(node, 0)
}

/// The value at place `n` of a list as written, or nothing.
pub(crate) fn raw_arg(node: Node<'_>, n: usize) -> &[u8] {
    node.arg(n).map_or(&[], Node::raw)
}

pub(crate) fn first_length(node: Node) -> Option<Nm> {
    node.arg(0)?.length()
}

pub(crate) fn first_number(node: Node) -> Option<f64> {
    node.arg(0)?.number()
}

/// A name as written, without the quotes that only some versions put round it.
pub(crate) fn unquoted(raw: &[u8]) -> &[u8] {
    raw.strip_prefix(b"\"")
        .and_then(|r| r.strip_suffix(b"\""))
        .unwrap_or(raw)
}

/// The first two values of a list.
pub(crate) fn pair(node: Node) -> Option<(Nm, Nm)> {
    let mut args = node.args();
    Some((args.next()?.length()?, args.next()?.length()?))
}

pub(crate) fn point(node: Node) -> Option<Point> {
    pair(node).map(|(x, y)| Point::new(x, y))
}

/// The third value of an `at` list, in degrees.
pub(crate) fn angle(at: Node) -> f64 {
    at.arg(2).and_then(Node::number).unwrap_or(0.0)
}

//! Which lines a table draws between and round its cells, and how.

use ecad_model::{CellBox, Point, TableLines, table_lines};

use super::{Stroke, stroke};
use crate::Node;
use crate::notes::Notes;

/// The line round a table, the one between its cells, and which of them are drawn.
pub(crate) fn table_looks<'a>(node: Node<'a>, notes: &mut Notes<'a>) -> (Stroke, Stroke, TableLines) {
    let (border, separators) = (node.get("border"), node.get("separators"));
    let on = |part: Option<Node>, name| part.and_then(|p| p.get(name)).is_some_and(Node::is_on);
    let shown = TableLines {
        outside: on(border, "external"),
        header: on(border, "header"),
        rows: on(separators, "rows"),
        columns: on(separators, "cols"),
    };
    let mut line = |part: Option<Node<'a>>| {
        let own = part.and_then(|p| p.get("stroke"));
        own.map_or(Stroke::NONE, |own| stroke(own, notes))
    };
    (line(border), line(separators), shown)
}

/// How many columns a table has. `None`, with a note, when they don't go into its cells.
pub(crate) fn column_count<'a>(node: Node<'a>, cells: usize, notes: &mut Notes<'a>) -> Option<usize> {
    let count = node.get("column_count").and_then(|c| c.arg(0)?.integer());
    let count = usize::try_from(count.unwrap_or(0)).unwrap_or(0);
    if count == 0 || cells == 0 || !cells.is_multiple_of(count) {
        notes.problem("a table with missing cells", node);
        return None;
    }
    Some(count)
}

/// How many columns and rows a cell covers.
pub(crate) fn cell_span(cell: Node) -> (u32, u32) {
    let covers = |n| cell.get("span").and_then(|s| s.arg(n)?.integer()).unwrap_or(1);
    let count = |n| u32::try_from(covers(n)).unwrap_or(0);
    (count(0), count(1))
}

/// The lines of a table on a board.
pub(crate) fn table_rules<'a>(node: Node<'a>, cells: &[CellBox], notes: &mut Notes<'a>) -> Vec<(Point, Point, Stroke)> {
    let Some(columns) = column_count(node, cells.len(), notes) else {
        return Vec::new();
    };
    let (border, separators, shown) = table_looks(node, notes);
    let lines = table_lines(columns, cells, shown);
    let drawn = |(start, end, in_border)| (start, end, if in_border { border } else { separators });
    lines.into_iter().map(drawn).collect()
}

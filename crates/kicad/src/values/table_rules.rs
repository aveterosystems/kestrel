//! The lines a table draws between and round its cells.
//!
//! Ported from KiCad's `pcbnew/pcb_table.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::Point;

use super::{Stroke, stroke};
use crate::Node;
use crate::notes::Notes;

/// A cell as the lines need it: its corners from the top left and clockwise, and how many columns
/// and rows it covers.
type CellBox = ([Point; 4], (i64, i64));

pub(crate) fn table_rules<'a>(node: Node<'a>, cells: &[CellBox], notes: &mut Notes<'a>) -> Vec<(Point, Point, Stroke)> {
    let columns = node.get("column_count").and_then(|c| c.arg(0)?.integer()).unwrap_or(0);
    let columns = usize::try_from(columns).unwrap_or(0);
    if columns == 0 || cells.is_empty() || !cells.len().is_multiple_of(columns) {
        notes.problem("a table whose cells do not fill its columns", node);
        return Vec::new();
    }
    let rows = cells.len() / columns;
    let mut rule = |part: Option<Node<'a>>| {
        let own = part.and_then(|p| p.get("stroke")).map(|s| stroke(s, notes));
        let on = |name| part.and_then(|p| p.get(name)).is_some_and(Node::is_on);
        (
            own.unwrap_or(Stroke::NONE),
            on("external") || on("rows"),
            on("header") || on("cols"),
        )
    };
    let (border, external, header) = rule(node.get("border"));
    let (inner, by_row, by_column) = rule(node.get("separators"));
    let mut lines = Vec::new();
    for (n, (corners, span)) in cells.iter().enumerate() {
        let (row, column) = (n / columns, n % columns);
        let in_header = row == 0 && header;
        let style = if in_header { border } else { inner };
        let ends_inside = |from: usize, span: i64, all: usize| span != 0 && from as i64 + span != all as i64;
        if column + 1 < columns && (in_header || by_column) && ends_inside(column, span.0, columns) {
            lines.push((corners[1], corners[2], style));
        }
        if row + 1 < rows && (in_header || by_row) && ends_inside(row, span.1, rows) {
            lines.push((corners[2], corners[3], style));
        }
    }
    if external {
        let corner = |row: usize, column: usize, n: usize| cells[row * columns + column].0[n];
        let corners = [
            corner(0, 0, 0),
            corner(0, columns - 1, 1),
            corner(rows - 1, columns - 1, 2),
            corner(rows - 1, 0, 3),
        ];
        lines.extend((0..4).map(|n| (corners[n], corners[(n + 1) % 4], border)));
    }
    lines
}

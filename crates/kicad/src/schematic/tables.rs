//! Tables. Their cells say the same as text boxes.

use ecad_model::{Cell, Nm, Point, Rect, Table, TableLine};

use super::reader::{Reader, words_of};
use super::text_boxes::Written;
use crate::Node;
use crate::values::{Stroke, cell_span, column_count, shared_text, table_looks};

impl<'a> Reader<'a> {
    pub fn table(&mut self, node: Node<'a>) -> Option<Table> {
        let cells: Vec<_> = node.get("cells").into_iter().flat_map(Node::args).collect();
        let columns = column_count(node, cells.len(), &mut self.notes)?;
        let (border, separators, shown) = table_looks(node, &mut self.notes);
        let mut areas = Vec::new();
        let mut upright = false;
        let mut read = Vec::new();
        for cell in cells {
            let written = self.read_text_box(cell);
            upright |= written.is_upright();
            let Some(area) = written.area() else {
                self.notes.problem("a cell of a table without a place and size", cell);
                return None;
            };
            areas.push(area);
            read.push(self.cell(cell, written));
        }
        let size = |area: &Rect, across: bool| match across != upright {
            true => area.max.x - area.min.x,
            false => area.max.y - area.min.y,
        };
        let sizes = |name, count: usize, cell_of: &dyn Fn(usize) -> usize, across| -> Vec<Nm> {
            let given = node.get(name).into_iter().flat_map(Node::args);
            let given: Vec<_> = given.map_while(Node::length).filter(|&size| size > 0).collect();
            match given.len() == count {
                true => given,
                false => (0..count).map(|n| size(&areas[cell_of(n)], across)).collect(),
            }
        };
        let first = areas[0];
        Some(Table {
            at: match upright {
                true => Point::new(first.min.x, first.max.y),
                false => first.min,
            },
            upright,
            columns: sizes("column_widths", columns, &|n| n, true),
            rows: sizes("row_heights", areas.len() / columns, &|n| n * columns, false),
            cells: read,
            border: line(border),
            separators: line(separators),
            shown,
            src: Some(node.id()),
        })
    }

    fn cell(&mut self, node: Node<'a>, written: Written<'a>) -> Cell {
        Cell {
            text: words_of(node).next().map(shared_text).unwrap_or_default(),
            fill: written.fill,
            span: cell_span(node),
            src: Some(node.id()),
            style: self.box_style(written),
        }
    }
}

fn line(stroke: Stroke) -> TableLine {
    TableLine {
        width: stroke.width,
        style: stroke.style.unwrap_or_default(),
        colour: stroke.colour,
    }
}

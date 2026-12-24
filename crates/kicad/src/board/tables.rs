//! Tables, as the lines and texts KiCad draws for them.
//!
//! Ported from KiCad's `pcbnew/pcb_table.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{MM, Text};

use super::items::Items;
use super::reader::{Frame, Reader};
use super::shapes::line;
use crate::Node;
use crate::values::table_rules;

impl<'a> Reader<'a> {
    pub fn table(&self, node: Node<'a>, frame: &Frame, items: &mut Items<'a>) {
        let notes = &mut items.notes;
        let Some(layer) = self.layers.of_item(node.get("layer"), node, notes) else {
            return;
        };
        let mut cells = Vec::new();
        for cell in node.get("cells").into_iter().flat_map(Node::args) {
            match self.read_text_box(cell, frame, notes) {
                Some(cell) => cells.push(cell),
                None => return,
            }
        }
        notes.approximate("a table, whose text is not broken to its cells", node);
        let boxes: Vec<_> = cells.iter().map(|cell| (cell.corners, cell.span)).collect();
        for (start, end, stroke) in table_rules(node, &boxes, notes) {
            let width = if stroke.width > 0 { stroke.width } else { MM / 10 };
            let mut rule = line(start, end, width, layer, node);
            rule.style = stroke.style.unwrap_or_default();
            items.shapes.push(rule);
        }
        // Whatever changes a table changes all of it, so its texts go by its number and not their own.
        let src = Some(node.id());
        let texts = cells.into_iter().filter_map(|cell| cell.text);
        items.texts.extend(texts.map(|text| Text { src, ..text }));
    }
}

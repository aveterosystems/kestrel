//! Targets: the marks that line up the films of a board.
//!
//! Ported from KiCad's `pcbnew/plot_brditems_plotter.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{MM, Point, Shape, ShapeKind};

use super::items::Items;
use super::reader::Reader;
use super::shapes::line;
use crate::Node;
use crate::values::{first_length, point};

impl<'a> Reader<'a> {
    pub fn target(&self, node: Node<'a>, items: &mut Items<'a>) {
        let (Some(at), Some(size)) = (node.get("at").and_then(point), node.get("size").and_then(first_length)) else {
            items.notes.problem("a target without a place and size", node);
            return;
        };
        let Some(layer) = self.layers.of_item(node.get("layer"), node, &mut items.notes) else {
            return;
        };
        let width = node
            .get("width")
            .and_then(first_length)
            .filter(|&width| width > 0)
            .unwrap_or(MM / 10);
        let arm = size / 2;
        let (radius, ends) = if node.has("x") {
            (arm, [Point::new(arm, arm), Point::new(arm, -arm)])
        } else {
            (size / 3, [Point::new(arm, 0), Point::new(0, arm)])
        };
        for end in ends {
            items.shapes.push(line(at - end, at + end, width, layer, node));
        }
        items.shapes.push(Shape {
            kind: ShapeKind::Circle { centre: at, radius },
            ..line(at, at, width, layer, node)
        });
    }
}

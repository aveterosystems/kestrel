//! Sends each item to the file that reads it, on a board and in a footprint.

use std::sync::Arc;

use ecad_model::{Group, Nm, Placement, Point};

use super::items::Items;
use super::layers::LayerTable;
use super::nets::NetTable;
use crate::Node;
use crate::values::{new_overbars, shared_text};

/// What has to be known to read any item. The files beside this one add the reading itself.
pub(super) struct Reader<'a> {
    pub version: u32,
    pub layers: LayerTable,
    pub nets: NetTable<'a>,
    pub mask_margin: Nm,
}

/// Where a list of items stands: on the board, or in a footprint.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub place: Placement,
    pub in_footprint: bool,
}

impl Frame {
    const BOARD: Self = Self {
        place: Placement {
            at: Point::ZERO,
            angle: 0.0,
        },
        in_footprint: false,
    };

    /// From the board to here.
    pub fn local(&self, p: Point) -> Point {
        if self.in_footprint {
            (p - self.place.at).rotated(-self.place.angle)
        } else {
            p
        }
    }
}

impl<'a> Reader<'a> {
    /// One item of the board.
    pub fn item(&self, node: Node<'a>, items: &mut Items<'a>) {
        match node.head() {
            b"segment" | b"arc" => self.track(node, items),
            b"via" => self.via(node, items),
            b"footprint" | b"module" => self.footprint(node, items),
            b"zone" => self.zone(node, items),
            b"gr_text" => {
                let value = node.args().find(|v| !v.is_list() && v.raw() != b"locked");
                let value = value.map(|v| self.words(v)).unwrap_or_default();
                let text = self.text(node, value, &Frame::BOARD, &mut items.notes);
                items.texts.extend(text);
            }
            b"target" => self.target(node, items),
            b"group" => items.groups.push(group(node)),
            b"generated" => {
                items.groups.push(group(node));
                // Its tracks are on the board like any others. Only how they were made is not kept.
                items.notes.left_out(node);
            }
            _ => self.drawing(node, &Frame::BOARD, items),
        }
    }

    /// Whatever may stand both on a board and in a footprint.
    pub fn drawing(&self, node: Node<'a>, frame: &Frame, items: &mut Items<'a>) {
        match node.head() {
            b"gr_line" | b"gr_arc" | b"gr_circle" | b"gr_rect" | b"gr_poly" | b"gr_curve" | b"fp_line" | b"fp_arc"
            | b"fp_circle" | b"fp_rect" | b"fp_poly" | b"fp_curve" => {
                let shapes = self.shapes(node, None, &mut items.notes);
                items.shapes.extend(shapes);
            }
            b"dimension" => self.dimension(node, frame, items),
            b"gr_text_box" | b"fp_text_box" => self.text_box(node, frame, items),
            b"table" => self.table(node, frame, items),
            b"image" | b"barcode" | b"point" => items.notes.left_out(node),
            _ => items.notes.unknown(node),
        }
    }

    /// Text as it is written today, whichever version wrote it.
    pub fn words(&self, node: Node<'a>) -> Arc<str> {
        let text = node.text();
        if self.version < 20210606 {
            new_overbars(&text).into()
        } else {
            text.into()
        }
    }

    /// A zero in older files meant that the item has no value of its own.
    pub fn own_value<T: PartialEq + Default>(&self, value: Option<T>) -> Option<T> {
        value.filter(|v| self.version > 20240201 || *v != T::default())
    }
}

fn group(node: Node) -> Group {
    let name = node
        .arg(0)
        .filter(|n| !n.is_list())
        .or_else(|| node.get("name")?.arg(0));
    let members = node.get("members").into_iter().flat_map(Node::args);
    Group {
        name: name.map(shared_text).unwrap_or_default(),
        members: members.map(shared_text).collect(),
    }
}

//! Wires and buses, and the marks on them.

use ecad_model::{Junction, Point, Wire, WireKind};

use super::reader::Reader;
use crate::Node;
use crate::values::{colour, first_length, point, stroke};

impl<'a> Reader<'a> {
    pub fn wire(&mut self, node: Node<'a>, kind: WireKind) -> Option<Wire> {
        let ends = node
            .get("pts")
            .and_then(|pts| Some((point(pts.arg(0)?)?, point(pts.arg(1)?)?)));
        let Some((start, end)) = ends else {
            self.notes.problem("a wire without two ends", node);
            return None;
        };
        let stroke = node.get("stroke").map(|s| stroke(s, &mut self.notes));
        Some(Wire {
            kind,
            start,
            end,
            width: stroke.as_ref().map_or(0, |s| s.width),
            style: stroke.as_ref().and_then(|s| s.style).unwrap_or_default(),
            colour: stroke.and_then(|s| s.colour),
            src: Some(node.id()),
        })
    }

    pub fn junction(&mut self, node: Node<'a>) -> Option<Junction> {
        let Some(at) = node.get("at").and_then(point) else {
            self.notes.problem("a junction without a place", node);
            return None;
        };
        if let Some(own_colour) = node.get("color").filter(|c| colour(*c).is_some()) {
            self.notes.left_out(own_colour);
        }
        Some(Junction {
            at,
            diameter: node.get("diameter").and_then(first_length).unwrap_or(0),
            src: Some(node.id()),
        })
    }

    pub fn no_connect(&mut self, node: Node<'a>) -> Option<Point> {
        let at = node.get("at").and_then(point);
        if at.is_none() {
            self.notes.problem("a no-connect mark without a place", node);
        }
        at
    }

    /// Both ends of the short slanted line from a wire to a bus.
    pub fn bus_entry(&mut self, node: Node<'a>) -> Option<(Point, Point)> {
        let (Some(at), Some(size)) = (node.get("at").and_then(point), node.get("size").and_then(point)) else {
            self.notes.problem("a bus entry without a place and size", node);
            return None;
        };
        let stroke = node.get("stroke").map(|s| stroke(s, &mut self.notes));
        if stroke.is_some_and(|s| s.width != 0 || s.style.is_some() || s.colour.is_some()) {
            self.notes.approximate("the line style of a bus entry", node);
        }
        Some((at, at + size))
    }
}

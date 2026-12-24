//! Wires, buses, junctions, no-connect marks and bus entries.

use ecad_model::*;

use super::super::fragment::Fragment;
use super::super::points::{at, pts};
use super::UNSAVED;
use super::looks::{put, stroke};
use super::words::Words;
use crate::{Error, Node, length};

impl Words {
    pub fn wire(self, wire: &Wire, uuid: &str) -> String {
        let kind = match wire.kind {
            WireKind::Wire => "wire",
            WireKind::Bus => "bus",
        };
        let line = stroke(wire.width, wire.style, wire.colour, "default");
        format!("({kind} {} {line} {})", pts(&[wire.start, wire.end]), self.uuid(uuid))
    }

    pub fn change_wire(self, f: &mut Fragment, node: Node, old: &Wire, new: &Wire) -> Result<(), Error> {
        if old.kind != new.kind {
            return Err(UNSAVED);
        }
        let ends = node.get("pts").ok_or(UNSAVED)?;
        for (n, p) in [new.start, new.end].into_iter().enumerate() {
            f.point(ends.arg(n).ok_or(UNSAVED)?, p)?;
        }
        if (old.width, old.style, old.colour) != (new.width, new.style, new.colour) {
            let line = stroke(new.width, new.style, new.colour, "default");
            put(f, node, "stroke", &["pts"], Some(&line))?;
        }
        Ok(())
    }

    pub fn junction(self, junction: &Junction, uuid: &str) -> String {
        let (place, size) = (at("at", junction.at), length(junction.diameter));
        format!(
            "(junction {place} (diameter {size}) (color 0 0 0 0) {})",
            self.uuid(uuid)
        )
    }

    pub fn change_junction(self, f: &mut Fragment, node: Node, new: &Junction) -> Result<(), Error> {
        f.point(node.get("at").ok_or(UNSAVED)?, new.at)?;
        match node.get("diameter") {
            None if new.diameter == 0 => Ok(()),
            _ => f.setting(node, "diameter", &["at"], new.diameter),
        }
    }

    pub fn no_connect(self, place: Point, uuid: &str) -> String {
        format!("(no_connect {} {})", at("at", place), self.uuid(uuid))
    }

    pub fn bus_entry(self, (from, to): (Point, Point), uuid: &str) -> String {
        let line = stroke(0, LineStyle::Solid, None, "default");
        format!(
            "(bus_entry {} {} {line} {})",
            at("at", from),
            at("size", to - from),
            self.uuid(uuid)
        )
    }
}

pub(super) fn change_no_connect(f: &mut Fragment, node: Node, place: Point) -> Result<(), Error> {
    f.point(node.get("at").ok_or(UNSAVED)?, place)
}

pub(super) fn change_bus_entry(f: &mut Fragment, node: Node, (from, to): (Point, Point)) -> Result<(), Error> {
    f.point(node.get("at").ok_or(UNSAVED)?, from)?;
    f.point(node.get("size").ok_or(UNSAVED)?, to - from)
}

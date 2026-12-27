//! Names, figures and lists as the answers of the tools have them.

pub(super) use ecad_actions::words::{counted, listed, mm, trimmed};
use ecad_model::{NetId, Point, to_mm};

use super::Known;

pub(super) fn at(place: Point) -> String {
    format!("x {:.2}, y {:.2} mm", to_mm(place.x), to_mm(place.y))
}

impl Known {
    /// The short name of a net, or its whole one if another net has the same short name.
    pub(super) fn net_name(&self, net: NetId) -> String {
        let short = self.design.net_name(net);
        let same = |other: &&NetId| **other != net && self.design.net_name(**other) == short;
        match self.design.facts.net_list.iter().any(|other| same(&other)) {
            true if net != NetId::NONE => self.whole_name(net),
            _ => short,
        }
    }

    pub(super) fn whole_name(&self, net: NetId) -> String {
        let found = self.design.board.nets.get(net.0 as usize);
        found.map_or(String::new(), |net| net.name.to_string())
    }

    pub(super) fn part_name(&self, part: usize) -> &str {
        let found = self.design.board.footprints.get(part);
        found.map_or("", |part| part.reference())
    }
}

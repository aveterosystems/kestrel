//! Names, figures and lists as the answers of the tools have them.

use ecad_model::{NetId, Nm, Point, to_mm};

use super::Known;

pub(super) fn mm(length: Nm) -> String {
    format!("{} mm", trimmed(to_mm(length), 3))
}

pub(super) fn at(place: Point) -> String {
    format!("x {:.2}, y {:.2} mm", to_mm(place.x), to_mm(place.y))
}

/// Without noughts at the end, which say nothing.
pub(super) fn trimmed(figure: f64, digits: usize) -> String {
    let text = format!("{figure:.digits$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

pub(super) fn counted(count: usize, one: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    }
}

/// The first of them with commas between, and how many more there are.
pub(super) fn listed<T: AsRef<str>>(all: impl IntoIterator<Item = T>, most: usize) -> String {
    let all: Vec<T> = all.into_iter().collect();
    let shown: Vec<&str> = all.iter().take(most).map(AsRef::as_ref).collect();
    let shown = shown.join(", ");
    match all.len().saturating_sub(most) {
        0 if all.is_empty() => "none".to_owned(),
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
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

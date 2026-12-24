//! Whether a dot belongs where things meet.
//!
//! Ported from KiCad's `eeschema/junction_helpers.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::*;

use super::index::Wiring;
use crate::schematic::contacts::Kind;

/// What meets at a place.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::schematic) struct Meeting {
    pub has_dot: bool,
    /// Whether three ways or more lead from here, for wires or for buses.
    pub is_fork: bool,
    has_entry: bool,
    /// Whether several wires meet at a bus entry, or several buses.
    several_at_entry: bool,
}

impl Meeting {
    /// Whether a dot may stand here.
    pub fn allows_dot(self) -> bool {
        self.is_fork && (!self.has_entry || self.several_at_entry)
    }
}

/// The ways that lead from a place, of the wires or of the buses.
#[derive(Default)]
struct Ways {
    /// The directions of lines, made as short as whole numbers allow.
    lines: HashSet<(Nm, Nm)>,
    /// Pins and bus entries, which are a way each.
    others: usize,
    /// Directions of lines that pass, which count only when something breaks them.
    passing: HashSet<(Nm, Nm)>,
    is_broken: bool,
    /// How many lines end here.
    ends: usize,
}

impl Ways {
    fn directions(&self) -> usize {
        let passing = self.passing.iter().filter(|_| self.is_broken);
        self.lines.iter().chain(passing).collect::<HashSet<_>>().len()
    }

    fn count(&self) -> usize {
        self.directions() + self.others
    }
}

impl Wiring<'_> {
    /// What meets at a place. `crossings` lets lines that cross there without a dot count as meeting, which
    /// tells whether a dot may be put there.
    pub fn meeting(&self, place: Point, crossings: bool) -> Meeting {
        let here = self.contacts.at(place);
        let has_dot = here.iter().any(|c| c.kind == Kind::Junction);
        let mut wires = self.lines_at(place, WireKind::Wire, has_dot || crossings);
        let mut buses = self.lines_at(place, WireKind::Bus, has_dot || crossings);
        wires.is_broken |= crossings && !wires.passing.is_empty();
        buses.is_broken |= crossings && !buses.passing.is_empty();

        let (mut parts, mut entries) = (HashSet::new(), HashSet::new());
        for c in here {
            match c.kind {
                Kind::Pin => drop(parts.insert(c.src)),
                Kind::Entry => drop(entries.insert(c.src)),
                Kind::Label { bus: true } => buses.is_broken = true,
                Kind::Label { bus: false } => wires.is_broken = true,
                _ => {}
            }
        }
        wires.others = parts.len() + entries.len();
        buses.others = entries.len();
        wires.is_broken |= wires.others > 0;
        buses.is_broken |= buses.others > 0;

        let wires_at_entry = wires.count() > 2 && buses.count() == 1;
        let buses_at_entry = buses.directions() >= 3 && buses.ends > 0;
        Meeting {
            has_dot,
            is_fork: wires.count() >= 3 || buses.count() >= 3,
            has_entry: !entries.is_empty(),
            several_at_entry: wires_at_entry || buses_at_entry,
        }
    }

    /// The lines of one kind at a place. Two pieces that make up one line pass it, unless `apart`.
    fn lines_at(&self, place: Point, kind: WireKind, apart: bool) -> Ways {
        let mut ways = Ways::default();
        let through = self.through(place);
        let lines = || through.iter().map(|&n| self.wire(n));
        let (mut ending, mut passing) = (Vec::new(), Vec::new());
        for wire in lines().filter(|w| w.kind == kind && w.start != w.end) {
            if wire.start == place || wire.end == place {
                let other = if wire.start == place { wire.end } else { wire.start };
                ending.push((shortened(other - place), wire));
            } else {
                passing.push((shortened(wire.end - place), wire));
            }
        }
        let distinct: HashSet<_> = ending.iter().map(|e| e.0).collect();
        let is_one = |&(way, wire): &((Nm, Nm), &Wire)| {
            let back = (-way.0, -way.1);
            let goes_on = ending.iter().any(|e| e.0 == back && is_alike(e.1, wire));
            goes_on
                || passing
                    .iter()
                    .any(|p| [way, back].contains(&p.0) && is_alike(p.1, wire))
        };
        let merges = !apart && distinct.len() < 3;
        for end in &ending {
            if merges && is_one(end) {
                ways.passing.extend([end.0, (-end.0.0, -end.0.1)]);
            } else {
                ways.lines.insert(end.0);
                ways.ends += 1;
            }
        }
        let both = passing.iter().flat_map(|(way, _)| [*way, (-way.0, -way.1)]);
        ways.passing.extend(both);
        ways.is_broken = ways.ends > 0;
        ways
    }
}

/// Whether two wires are drawn the same, so that they can be one.
pub(super) fn is_alike(a: &Wire, b: &Wire) -> bool {
    (a.kind, a.width, a.style, a.colour) == (b.kind, b.width, b.style, b.colour)
}

/// A direction as the shortest step of whole numbers along it.
pub(super) fn shortened(way: Point) -> (Nm, Nm) {
    let (mut a, mut b) = (way.x.abs(), way.y.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    (way.x / a.max(1), way.y / a.max(1))
}

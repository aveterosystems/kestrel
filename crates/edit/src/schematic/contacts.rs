//! The places on a sheet where things can be joined.

use std::collections::{BTreeSet, HashMap};

use ecad_model::*;

use super::work::Work;

/// What stands at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    /// A pin of a symbol or of a child sheet.
    Pin,
    Label {
        bus: bool,
    },
    Junction,
    Cross,
    /// The end of a bus entry.
    Entry,
    /// The end of a wire or a bus, and which one of the two it is.
    End {
        bus: bool,
        last: bool,
    },
}

/// One end of something, or all there is of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Contact {
    pub at: Point,
    pub kind: Kind,
    /// The number of the item it is part of.
    pub src: u32,
    /// Which pin of a child sheet it is.
    pub pin: Option<usize>,
}

/// Where the pins of a symbol are, for every unit that it is somewhere.
pub(super) fn pin_places(library: &[std::sync::Arc<SymbolDef>], symbol: &Symbol) -> Vec<Point> {
    let units: BTreeSet<u32> = symbol.instances.iter().map(|i| i.unit).chain([symbol.unit]).collect();
    let Some(def) = symbol.def.and_then(|d| library.get(d)) else {
        return Vec::new();
    };
    let here = def.units.iter().filter(|u| u.unit == 0 || units.contains(&u.unit));
    let here = here.filter(|u| u.body == 0 || u.body == symbol.body);
    here.flat_map(|u| &u.pins).map(|p| symbol.apply(p.at)).collect()
}

/// Every contact on a sheet, in an order that only goes by what is on it.
pub(super) fn all(work: &Work) -> Vec<Contact> {
    let mut all = Vec::new();
    let mut add = |at: Point, kind: Kind, src: Source, pin: Option<usize>| {
        let src = src.unwrap_or(u32::MAX);
        all.push(Contact { at, kind, src, pin });
    };
    for s in &work.symbols {
        pin_places(&work.library, s)
            .into_iter()
            .for_each(|p| add(p, Kind::Pin, s.src, None));
    }
    for c in &work.children {
        c.pins
            .iter()
            .enumerate()
            .for_each(|(n, p)| add(p.at, Kind::Pin, c.src, Some(n)));
    }
    all.extend(work.labels.iter().map(of_label));
    let mut add = |at: Point, kind: Kind, src: Source| {
        let src = src.unwrap_or(u32::MAX);
        all.push(Contact {
            at,
            kind,
            src,
            pin: None,
        });
    };
    work.junctions.iter().for_each(|j| add(j.at, Kind::Junction, j.src));
    work.crosses.iter().for_each(|c| add(c.at, Kind::Cross, c.src));
    for e in &work.entries {
        add(e.from, Kind::Entry, e.src);
        add(e.to, Kind::Entry, e.src);
    }
    all.extend(work.wires.iter().flat_map(wire_ends));
    all
}

pub(super) fn of_label(label: &Label) -> Contact {
    let bus = label.kind != LabelKind::Directive && ecad_nets::is_bus(&label.text);
    Contact {
        at: label.at,
        kind: Kind::Label { bus },
        src: label.src.unwrap_or(u32::MAX),
        pin: None,
    }
}

/// The two ends of a wire.
pub(super) fn wire_ends(wire: &Wire) -> [Contact; 2] {
    [(wire.start, false), (wire.end, true)].map(|(at, last)| Contact {
        at,
        kind: Kind::End {
            bus: wire.kind == WireKind::Bus,
            last,
        },
        src: wire.src.unwrap_or(u32::MAX),
        pin: None,
    })
}

/// Contacts by where they are.
#[derive(Clone, Debug, Default)]
pub(super) struct Contacts {
    by_place: HashMap<Point, Vec<Contact>>,
    /// The places on each upright and each level line.
    by_x: HashMap<Nm, Vec<Point>>,
    by_y: HashMap<Nm, Vec<Point>>,
}

impl Contacts {
    pub fn on(work: &Work) -> Self {
        let mut contacts = Self::default();
        all(work).into_iter().for_each(|c| contacts.add(c));
        contacts
    }

    pub fn add(&mut self, contact: Contact) {
        let is_new = !self.by_place.contains_key(&contact.at);
        let here = self.by_place.entry(contact.at).or_default();
        here.push(contact);
        if is_new {
            self.by_x.entry(contact.at.x).or_default().push(contact.at);
            self.by_y.entry(contact.at.y).or_default().push(contact.at);
        }
    }

    /// Takes out one contact like this.
    pub fn remove(&mut self, contact: Contact) {
        let Some(here) = self.by_place.get_mut(&contact.at) else {
            return;
        };
        if let Some(n) = here.iter().position(|c| *c == contact) {
            here.remove(n);
        }
        // An empty place stays in the lists of its lines, where it does no harm.
    }

    pub fn at(&self, place: Point) -> &[Contact] {
        self.by_place.get(&place).map_or(&[], |c| c)
    }

    /// Every place with something at it.
    pub fn places(&self) -> impl Iterator<Item = Point> {
        self.by_place
            .iter()
            .filter(|here| !here.1.is_empty())
            .map(|here| *here.0)
    }

    /// The places on a line, with those at its ends.
    pub fn along(&self, start: Point, end: Point) -> Vec<Point> {
        let near: Box<dyn Iterator<Item = &Point>> = if start.x == end.x {
            Box::new(self.by_x.get(&start.x).into_iter().flatten())
        } else if start.y == end.y {
            Box::new(self.by_y.get(&start.y).into_iter().flatten())
        } else {
            Box::new(self.by_place.keys())
        };
        let here = near.filter(|p| is_on(start, end, **p) && !self.at(**p).is_empty());
        let mut found: Vec<Point> = here.copied().collect();
        found.sort();
        found
    }
}

/// Wires by the lines they lie on.
#[derive(Clone, Debug, Default)]
pub(super) struct Lines {
    by_x: HashMap<Nm, Vec<usize>>,
    by_y: HashMap<Nm, Vec<usize>>,
    slanted: Vec<usize>,
}

impl Lines {
    pub fn on(wires: &[Wire]) -> Self {
        let mut lines = Self::default();
        wires.iter().enumerate().for_each(|(n, w)| lines.add(n, w));
        lines
    }

    pub fn remove(&mut self, n: usize, wire: &Wire) {
        let list = if wire.start.x == wire.end.x {
            self.by_x.get_mut(&wire.start.x)
        } else if wire.start.y == wire.end.y {
            self.by_y.get_mut(&wire.start.y)
        } else {
            Some(&mut self.slanted)
        };
        if let Some(list) = list {
            list.retain(|&other| other != n);
        }
    }

    /// Wires that may lie on one line with this one.
    pub fn beside(&self, wire: &Wire) -> Vec<usize> {
        if wire.start.x == wire.end.x {
            self.by_x.get(&wire.start.x).cloned().unwrap_or_default()
        } else if wire.start.y == wire.end.y {
            self.by_y.get(&wire.start.y).cloned().unwrap_or_default()
        } else {
            self.slanted.clone()
        }
    }

    /// `n` is the place of the wire in the list that [`Self::through`] is asked with.
    pub fn add(&mut self, n: usize, wire: &Wire) {
        if wire.start.x == wire.end.x {
            self.by_x.entry(wire.start.x).or_default().push(n);
        } else if wire.start.y == wire.end.y {
            self.by_y.entry(wire.start.y).or_default().push(n);
        } else {
            self.slanted.push(n);
        }
    }

    /// The wires that have a place on them, their ends included, as places in `wires`.
    pub fn through(&self, wires: &[Wire], place: Point) -> Vec<usize> {
        let upright = self.by_x.get(&place.x).into_iter().flatten();
        let level = self.by_y.get(&place.y).into_iter().flatten();
        let near = upright.chain(level).chain(&self.slanted).copied();
        near.filter(|&n| is_on(wires[n].start, wires[n].end, place)).collect()
    }
}

/// Whether a place is on a line, its ends included. On a slanted one it may be a nanometre off, as places are whole
/// numbers.
pub(super) fn is_on(start: Point, end: Point, place: Point) -> bool {
    let (along, to) = (end - start, place - start);
    let across = along.x as i128 * to.y as i128 - along.y as i128 * to.x as i128;
    let inside = |a: Nm, b: Nm, p: Nm| a.min(b) <= p && p <= a.max(b);
    let square = |a: Nm| a as i128 * a as i128;
    across * across <= square(along.x) + square(along.y)
        && inside(start.x, end.x, place.x)
        && inside(start.y, end.y, place.y)
}

/// Whether a place is on a line but not at its ends.
pub(super) fn is_inside(wire: &Wire, place: Point) -> bool {
    place != wire.start && place != wire.end && is_on(wire.start, wire.end, place)
}

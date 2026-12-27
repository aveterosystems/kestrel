//! The wires and contacts of a sheet by where they are, while they change.

use std::collections::HashSet;

use ecad_model::*;

use crate::schematic::contacts::{Contact, Contacts, Kind, Lines, is_inside, of_label, wire_ends};
use crate::schematic::item::Picked;
use crate::schematic::motion::{Motion, carry};
use crate::schematic::work::Work;

/// A sheet with its wires at hand. Wires that go stay in the list until [`Self::finish`], so that places in
/// it hold.
pub(in crate::schematic) struct Wiring<'w> {
    pub work: &'w mut Work,
    pub contacts: Contacts,
    pub lines: Lines,
    gone: HashSet<usize>,
}

impl<'w> Wiring<'w> {
    pub fn on(work: &'w mut Work) -> Self {
        Self {
            contacts: Contacts::on(work),
            lines: Lines::on(&work.wires),
            gone: HashSet::new(),
            work,
        }
    }

    pub fn wire(&self, n: usize) -> &Wire {
        &self.work.wires[n]
    }

    /// The wires that have a place on them, their ends included.
    pub fn through(&self, place: Point) -> Vec<usize> {
        self.lines.through(&self.work.wires, place)
    }

    pub fn is_gone(&self, n: usize) -> bool {
        self.gone.contains(&n)
    }

    /// Gives a wire other ends.
    pub fn set_ends(&mut self, n: usize, start: Point, end: Point) {
        self.take_out(n);
        let wire = &mut self.work.wires[n];
        (wire.start, wire.end) = (start, end);
        self.put_in(n);
    }

    /// Adds a piece like the wire `n`, and returns its place.
    pub fn add_piece(&mut self, n: usize, start: Point, end: Point) -> usize {
        let src = self.work.copy_source(self.work.wires[n].src);
        let like = self.work.wires[n].clone();
        self.add_wire(Wire {
            start,
            end,
            src,
            ..like
        })
    }

    /// Adds a wire that has its number, and returns its place.
    pub fn add_wire(&mut self, wire: Wire) -> usize {
        self.work.wires.push(wire);
        self.put_in(self.work.wires.len() - 1);
        self.work.wires.len() - 1
    }

    pub fn remove_wire(&mut self, n: usize) {
        if self.gone.insert(n) {
            self.take_out(n);
        }
    }

    fn take_out(&mut self, n: usize) {
        let wire = &self.work.wires[n];
        self.lines.remove(n, wire);
        wire_ends(wire).into_iter().for_each(|c| self.contacts.remove(c));
    }

    fn put_in(&mut self, n: usize) {
        let wire = &self.work.wires[n];
        self.lines.add(n, wire);
        wire_ends(wire).into_iter().for_each(|c| self.contacts.add(c));
    }

    pub fn shift_label(&mut self, src: u32, by: Point) {
        for label in self.work.labels.iter().filter(|l| l.src == Some(src)) {
            self.contacts.remove(of_label(label));
        }
        let one = Picked {
            whole: HashSet::from([src]),
            ..Picked::default()
        };
        carry(self.work, &one, Motion::Shift(by));
        for label in self.work.labels.iter().filter(|l| l.src == Some(src)) {
            self.contacts.add(of_label(label));
        }
    }

    /// Breaks the wires that pass a place in two.
    pub fn break_at(&mut self, place: Point) {
        for n in self.through(place) {
            let (start, end) = (self.wire(n).start, self.wire(n).end);
            if is_inside(self.wire(n), place) {
                self.set_ends(n, start, place);
                self.add_piece(n, place, end);
            }
        }
    }

    /// Takes the stretch between two places on a wire out of it. Returns the new piece when both ends are left.
    pub fn take_stretch(&mut self, n: usize, from: Point, to: Point) -> Option<usize> {
        let (start, end) = (self.wire(n).start, self.wire(n).end);
        let is_first = start.distance(from) < start.distance(to);
        let (near, far) = if is_first { (from, to) } else { (to, from) };
        match (start == near, far == end) {
            (true, true) => self.remove_wire(n),
            (true, false) => self.set_ends(n, far, end),
            (false, true) => self.set_ends(n, start, near),
            (false, false) => {
                self.set_ends(n, start, near);
                return Some(self.add_piece(n, far, end));
            }
        }
        None
    }

    /// Puts a dot at a place and breaks the wires that pass it, as KiCad does.
    pub fn add_dot(&mut self, at: Point) {
        let src = self.work.new_source();
        self.work.junctions.push(Junction { at, diameter: 0, src });
        self.contacts.add(dot(at, src));
        self.break_at(at);
    }

    pub fn remove_dots(&mut self, at: Point) {
        let gone = |j: &Junction| j.at == at;
        let dots: Vec<Junction> = self.work.junctions.iter().filter(|j| gone(j)).copied().collect();
        self.work.junctions.retain(|j| !gone(j));
        dots.iter().for_each(|j| self.contacts.remove(dot(j.at, j.src)));
    }

    /// Takes the wires that went out of the list.
    pub fn finish(self) {
        let mut n = 0;
        self.work.wires.retain(|_| {
            n += 1;
            !self.gone.contains(&(n - 1))
        });
    }
}

fn dot(at: Point, src: Source) -> Contact {
    Contact {
        at,
        kind: Kind::Junction,
        src: src.unwrap_or(u32::MAX),
        pin: None,
    }
}

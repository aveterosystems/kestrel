//! Moving things with their wires still on them.
//!
//! What is moved takes along the ends of wires, labels and crosses that only it holds. Where something else
//! holds them too, a pin or a dot that stays, a new wire bridges the way between the two.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use ecad_model::*;

use super::index::Wiring;
use super::route::{Course, Router};
use super::stretch::{Stretched, stretch};
use super::tidy::tidy;
use crate::schematic::contacts::{self, Contact, Kind, is_inside};
use crate::schematic::item::Picked;
use crate::schematic::motion::{Motion, carry};
use crate::schematic::work::Work;

/// How wires that stay attached run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corners {
    /// Level and upright, with new corners where they need them.
    Right,
    /// Straight, at whatever angle.
    Free,
}

/// Moves the chosen things and what hangs on them.
pub(in crate::schematic) fn drag(work: &mut Work, picked: &Picked, motions: &[Motion], corners: Corners) {
    let picked = with_passengers(work, picked);
    split(work, &picked);
    let mut after = work.clone();
    motions.iter().for_each(|&motion| carry(&mut after, &picked, motion));
    let before = Wiring::on(work);
    let moves = moves(before.work, &after, &picked);
    let mut hanging = Hanging::default();
    for (&from, &to) in moves.iter().filter(|(from, to)| from != to) {
        hanging.find(&before, &picked, from, to);
    }
    let places = moves.iter().flat_map(|(a, b)| [*a, *b]).collect();
    hanging.lay(&before, &mut after, &picked, places, corners);
    *work = after;
}

/// The chosen things with what stands in the middle of chosen wires, which goes with them.
fn with_passengers(work: &Work, picked: &Picked) -> Picked {
    let mut all = picked.clone();
    let contacts = contacts::Contacts::on(work);
    for wire in work.wires.iter().filter(|w| picked.has(w.src)) {
        let bus = wire.kind == WireKind::Bus;
        for place in contacts.along(wire.start, wire.end) {
            let inside = is_inside(wire, place);
            let goes = |c: &&Contact| match c.kind {
                Kind::Entry => bus,
                Kind::Label { .. } | Kind::Junction | Kind::Cross => inside,
                Kind::Pin | Kind::End { .. } => false,
            };
            let goes = contacts.at(place).iter().filter(goes);
            all.whole
                .extend(goes.map(|c| c.src).filter(|src| !work.locked.contains(src)));
        }
    }
    all
}

/// Breaks the wires that are about to be pulled at one end where something holds them on the way.
fn split(work: &mut Work, picked: &Picked) {
    let mut wiring = Wiring::on(work);
    let moving = contacts::all(wiring.work).into_iter().filter(|c| is_picked(picked, c));
    let places: BTreeSet<Point> = moving.map(|c| c.at).collect();
    let pulled = places.iter().flat_map(|&p| wiring.through(p));
    let pulled: BTreeSet<usize> = pulled.filter(|&n| !picked.has(wiring.wire(n).src)).collect();
    let mut holds = BTreeSet::new();
    for wire in pulled.into_iter().map(|n| wiring.wire(n)) {
        let on = wiring.contacts.along(wire.start, wire.end).into_iter();
        holds.extend(on.filter(|&p| {
            let here = wiring.contacts.at(p).iter();
            is_inside(wire, p)
                && here.into_iter().any(|c| match c.kind {
                    Kind::Junction => true,
                    Kind::Entry => wire.kind == WireKind::Bus,
                    _ => false,
                })
        }));
    }
    holds.into_iter().for_each(|p| wiring.break_at(p));
    wiring.finish();
}

fn is_picked(picked: &Picked, contact: &Contact) -> bool {
    picked.whole.contains(&contact.src) || contact.pin.is_some_and(|pin| picked.pins.contains(&(contact.src, pin)))
}

/// Where each place that something chosen stands on goes.
fn moves(before: &Work, after: &Work, picked: &Picked) -> BTreeMap<Point, Point> {
    let mut moves = BTreeMap::new();
    for (old, new) in contacts::all(before).iter().zip(contacts::all(after)) {
        if is_picked(picked, old) {
            moves.entry(old.at).or_insert(new.at);
        }
    }
    moves
}

/// A new wire between something that moved and something that stayed.
struct Bridge {
    from: Point,
    to: Point,
    /// Whether what stayed is a pin.
    on_pin: bool,
    /// How it looks. Its places are not used.
    like: Wire,
    /// Wires and labels that stood at the place it leads to, which it may touch on the way.
    own: HashSet<u32>,
}

impl Bridge {
    fn is_level(&self) -> bool {
        let way = self.to - self.from;
        way.x.abs() >= way.y.abs()
    }
}

/// What hangs on the things that move.
#[derive(Default)]
pub(super) struct Hanging {
    stretched: Vec<Stretched>,
    bridges: Vec<Bridge>,
    /// Labels and crosses that go along, and how far.
    pub along: Vec<(u32, Point)>,
}

impl Hanging {
    fn find(&mut self, before: &Wiring, picked: &Picked, from: Point, to: Point) {
        let here = before.contacts.at(from);
        let (movers, others): (Vec<Contact>, Vec<Contact>) = here.iter().partition(|c| is_picked(picked, c));
        if movers.iter().all(|c| c.kind == Kind::Cross) {
            return;
        }
        let reaches_middle = |c: &Contact| matches!(c.kind, Kind::Label { .. } | Kind::Junction | Kind::Entry);
        let passing = before.through(from).into_iter().filter(|&n| {
            let wire = before.wire(n);
            let ends_move = [wire.start, wire.end]
                .iter()
                .any(|p| self.is_pulled(before, picked, *p));
            is_inside(wire, from) && !picked.has(wire.src) && !ends_move
        });
        let passing: Vec<usize> = passing.filter(|_| movers.iter().any(reaches_middle)).collect();
        let slides = passing.iter().any(|&n| {
            let wire = before.wire(n);
            contacts::is_on(wire.start, wire.end, to)
        });
        let holds = |c: &&Contact| {
            let marks = matches!(c.kind, Kind::Pin | Kind::Junction | Kind::Entry);
            marks || before.work.locked.contains(&c.src)
        };
        if others.iter().any(|c| holds(&c)) || !passing.is_empty() {
            if !slides || others.iter().any(|c| holds(&c)) {
                let on_pin = others.iter().any(|c| c.kind == Kind::Pin);
                let like = bridge_like(before, here, &passing, movers.iter().any(|c| c.kind == Kind::Entry));
                let passing = passing.iter().filter_map(|&n| before.wire(n).src);
                // Not a part, whose other pins are other nets.
                let own = here.iter().filter(|c| c.kind != Kind::Pin).map(|c| c.src);
                let own = own.chain(passing).collect();
                self.bridges.push(Bridge {
                    from,
                    to,
                    on_pin,
                    like,
                    own,
                });
            }
            return;
        }
        for other in others {
            match other.kind {
                Kind::End { last, .. } => self.pull(before, other.src, last, to),
                _ => self.along.push((other.src, to - from)),
            }
        }
    }

    /// Whether something chosen stands at a place.
    fn is_pulled(&self, before: &Wiring, picked: &Picked, place: Point) -> bool {
        before.contacts.at(place).iter().any(|c| is_picked(picked, c))
    }

    pub fn pull(&mut self, before: &Wiring, src: u32, last: bool, to: Point) {
        let known = self.stretched.iter().position(|s| before.wire(s.wire).src == Some(src));
        let known = known.or_else(|| {
            let wire = before.work.wires.iter().position(|w| w.src == Some(src))?;
            self.stretched.push(Stretched {
                wire,
                start: None,
                end: None,
            });
            Some(self.stretched.len() - 1)
        });
        if let Some(stretched) = known.and_then(|n| self.stretched.get_mut(n)) {
            *(if last { &mut stretched.end } else { &mut stretched.start }) = Some(to);
        }
    }

    /// Brings all of it to where it goes on the sheet as it is after the move, and tidies that at these places.
    pub fn lay(
        self,
        before: &Wiring,
        after: &mut Work,
        picked: &Picked,
        mut places: BTreeSet<Point>,
        corners: Corners,
    ) {
        self.take_along(after);
        let mut wiring = Wiring::on(after);
        let mut router = Router::new(&mut wiring, corners);
        let mut touched = stretch(before, &mut router, self.stretched, picked);
        for bridge in self.bridges {
            let course = Course::between(bridge.to, bridge.from, bridge.is_level(), bridge.on_pin);
            let path = router.best(&course, &bridge.own);
            places.extend(&path);
            touched.extend(router.lay_new(&path, bridge.like));
        }
        wiring.finish();
        touched.extend(&picked.whole);
        tidy(after, places, &touched);
    }

    fn take_along(&self, after: &mut Work) {
        for &(src, by) in &self.along {
            let one = Picked {
                whole: HashSet::from([src]),
                ..Picked::default()
            };
            carry(after, &one, Motion::Shift(by));
        }
    }
}

/// How a wire that joins things at a place looks: like the one that is there, if one is.
fn bridge_like(before: &Wiring, here: &[Contact], passing: &[usize], from_entry: bool) -> Wire {
    let ending = before.through(here[0].at).into_iter();
    let ending = ending.filter(|&n| !is_inside(before.wire(n), here[0].at));
    let is_wire = |c: &Contact| matches!(c.kind, Kind::End { bus: false, .. });
    let kind = if here.iter().any(is_wire) {
        WireKind::Wire
    } else if here
        .iter()
        .any(|c| matches!(c.kind, Kind::End { bus: true, .. } | Kind::Label { bus: true }))
        || (from_entry && passing.iter().any(|&n| before.wire(n).kind == WireKind::Bus))
    {
        WireKind::Bus
    } else {
        WireKind::Wire
    };
    let mut near = ending.chain(passing.iter().copied()).map(|n| before.wire(n));
    near.find(|w| w.kind == kind).cloned().unwrap_or(plain_wire(kind))
}

/// A wire with the usual look and no length.
pub(in crate::schematic) fn plain_wire(kind: WireKind) -> Wire {
    Wire {
        kind,
        start: Point::ZERO,
        end: Point::ZERO,
        width: 0,
        style: LineStyle::Solid,
        colour: None,
        src: None,
    }
}

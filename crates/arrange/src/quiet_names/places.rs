//! Where on a finished sheet there is room for the name of a net: along one of its wires, or at the end of a short wire
//! that goes off to free paper.

use std::collections::HashSet;

use ecad_edit::schematic::New;
use ecad_model::*;
use ecad_nets::{Group, Item, Page, pins, touches};

use crate::figures::{label_box, marks, pins_of, rooms, runs};
use crate::layout::lines;
use crate::squares::{Area, Cell, STEP, Way};
use crate::symbols::{label_of, label_room};

/// What a step costs that a name reaches past its wire.
const PAST: Nm = 2;
/// What it costs to read a name from the side, in the same steps.
const UPRIGHT: Nm = 12;
/// The longest wire that is drawn for a name alone. After that nobody sees at a glance what it belongs to.
const LONGEST: i32 = 8;

/// How much air a name should have to parts and texts. Where there is none, one that just fits is still better than no
/// name.
const AIR: [Nm; 2] = [450_000, 0];

/// A name, and the wire that it needs to get there.
pub(super) struct Place {
    pub label: Label,
    pub stub: Option<(Point, Point)>,
}

impl Place {
    /// What to put on the sheet for it.
    pub fn into_new(self) -> impl Iterator<Item = New> {
        let stub = self.stub.map(|(from, to)| New::Wire {
            kind: WireKind::Wire,
            path: vec![from, to],
        });
        stub.into_iter().chain([New::Label(self.label)])
    }
}

/// What a name mustn't lie on.
pub(super) struct Taken {
    /// Parts, texts, marks and lines.
    things: Vec<Rect>,
    wires: Vec<Rect>,
    pins: HashSet<Point>,
}

/// The wires and pins of the net that is to be named, and all other wires, buses too.
struct Own<'a> {
    wires: Vec<&'a Wire>,
    pins: Vec<Point>,
    others: Vec<&'a Wire>,
}

impl Taken {
    pub fn on(page: &Page) -> Self {
        let pins = pins_of(page);
        let things = rooms(page).into_iter().flatten();
        Self {
            things: things.chain(marks(page)).chain(lines(page)).collect(),
            wires: runs(page, &pins).collect(),
            pins,
        }
    }

    /// Keeps a place for what is put there.
    pub fn take(&mut self, place: &Place) {
        self.things.push(label_box(&place.label));
        self.wires.extend(place.stub.map(|(from, to)| Rect::around([from, to])));
    }

    /// The best free place for the name of a net.
    pub fn place(&self, page: &Page, group: &Group, name: &str) -> Option<Place> {
        let own = Own::of(page, group);
        let with = |air: Nm| {
            self.on_a_wire(&own, name, air)
                .or_else(|| self.on_a_stub(&own, name, air))
        };
        AIR.into_iter().find_map(with)
    }

    fn on_a_wire(&self, own: &Own, name: &str, air: Nm) -> Option<Place> {
        let mut best: Option<(Nm, Label)> = None;
        for wire in &own.wires {
            let ways = if wire.start.y == wire.end.y {
                [Way::Right, Way::Left]
            } else {
                [Way::Up, Way::Down]
            };
            for (at, way) in cells(wire).flat_map(|cell| ways.map(|way| (cell.point(), way))) {
                let label = label_of(LabelKind::Local, name, at, way);
                let cost = past(&label, wire, way) * PAST / STEP + if way.is_level() { 0 } else { UPRIGHT };
                let is_better = best.as_ref().is_none_or(|best| cost < best.0);
                if is_better && self.may_join(own, at) && self.is_free(&label_box(&label), air) {
                    best = Some((cost, label));
                }
            }
        }
        best.map(|(_, label)| Place { label, stub: None })
    }

    fn on_a_stub(&self, own: &Own, name: &str, air: Nm) -> Option<Place> {
        let on_wires = own.wires.iter().flat_map(|wire| cells(wire));
        let mut from: Vec<Cell> = on_wires
            .chain(own.pins.iter().filter_map(|&pin| Cell::at(pin)))
            .collect();
        from.retain(|cell| self.may_join(own, cell.point()));
        // The shortest one there is.
        (1..=LONGEST).find_map(|long| {
            let ends = from.iter().flat_map(|&from| Way::ALL.map(|way| (from, way)));
            ends.filter(|&(from, way)| self.is_open(own, from, way, long))
                .find_map(|(from, way)| {
                    let end = from.step(way, long).point();
                    let reads = if way.is_level() {
                        vec![way]
                    } else {
                        vec![Way::Right, Way::Left]
                    };
                    let labels = reads
                        .into_iter()
                        .map(|reads| label_of(LabelKind::Local, name, end, reads));
                    let label = labels.into_iter().find(|label| self.is_free(&label_box(label), air))?;
                    Some(Place {
                        label,
                        stub: Some((from.point(), end)),
                    })
                })
        })
    }

    fn is_free(&self, room: &Rect, air: Nm) -> bool {
        let wide = room.grown(air);
        !self.wires.iter().any(|wire| wire.intersects(room)) && !self.things.iter().any(|thing| thing.intersects(&wide))
    }

    /// Whether what is joined to this place of a net is joined to nothing else.
    fn may_join(&self, own: &Own, at: Point) -> bool {
        let is_own_pin = own.pins.contains(&at) || !self.pins.contains(&at);
        is_own_pin && !own.others.iter().any(|wire| touches(wire.start, wire.end, at, 0))
    }

    /// Whether a wire can go this way from a net without meeting anything.
    fn is_open(&self, own: &Own, from: Cell, way: Way, long: i32) -> bool {
        let is_clear = |cell: Cell| {
            let wires = own.wires.iter().chain(&own.others);
            let at = cell.point();
            !self.pins.contains(&at) && !wires.into_iter().any(|wire| touches(wire.start, wire.end, at, 0))
        };
        let (x, y) = way.unit();
        let half = Point::new(Nm::from(x) * STEP / 2, Nm::from(y) * STEP / 2);
        let run = Rect::around([from.point() + half, from.step(way, long).point()]);
        (1..=long).all(|step| is_clear(from.step(way, step))) && self.is_free(&run, 0)
    }
}

impl<'a> Own<'a> {
    fn of(page: &Page<'a>, group: &Group) -> Self {
        let sheet = page.sheet();
        let pin = |item: &Item| {
            let Item::Pin(symbol, pin) = *item else { return None };
            let symbol = sheet.symbols.get(symbol as usize)?;
            let pin = pins(sheet, symbol, page.unit(symbol)).nth(pin as usize)?;
            Some(symbol.apply(pin.at))
        };
        let items: HashSet<&Item> = group.items.iter().collect();
        let all = (0..).zip(sheet.wires.iter());
        let (wires, others): (Vec<_>, Vec<_>) = all.partition(|(n, _)| items.contains(&Item::Wire(*n)));
        Self {
            wires: wires.into_iter().map(|(_, wire)| wire).collect(),
            others: others.into_iter().map(|(_, wire)| wire).collect(),
            pins: group.items.iter().filter_map(pin).collect(),
        }
    }
}

/// The places on a wire that a name or another wire can begin at.
fn cells(wire: &Wire) -> impl Iterator<Item = Cell> + use<> {
    let is_straight = wire.start.x == wire.end.x || wire.start.y == wire.end.y;
    let ends = Cell::at(wire.start).zip(Cell::at(wire.end)).filter(|_| is_straight);
    ends.into_iter().flat_map(|(a, b)| Area::around([a, b]).cells())
}

/// How far a name reaches past the ends of its wire.
fn past(label: &Label, wire: &Wire, way: Way) -> Nm {
    let (room, line) = (label_room(label), Rect::around([wire.start, wire.end]));
    let (before, after) = if way.is_level() {
        (line.min.x - room.min.x, room.max.x - line.max.x)
    } else {
        (line.min.y - room.min.y, room.max.y - line.max.y)
    };
    before.max(0) + after.max(0)
}

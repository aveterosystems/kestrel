//! What lies at the ends of wires and under labels on one use of a sheet, to find loose ones.
//!
//! Ported from KiCad: the UpdateDanglingState of eeschema/sch_line.cpp, eeschema/sch_label.cpp and
//! eeschema/sch_bus_entry.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{HashMap, HashSet};

use ecad_model::*;
use ecad_nets::{Item, touches};

use super::checker::Pin;

/// How far a label may be off its wire.
const NEAR: Nm = 100;

pub(super) struct Ends {
    at: HashMap<Point, Vec<Item>>,
    /// Labels and sheet pins that touch nothing.
    loose: HashSet<Item>,
    /// For each wire, whether its start and its end touch nothing.
    pub wires: Vec<[bool; 2]>,
    pub entries: Vec<[bool; 2]>,
}

impl Ends {
    pub fn new(sheet: &Sheet, pins: &[Vec<Pin>]) -> Self {
        let mut at: HashMap<Point, Vec<Item>> = HashMap::new();
        let mut add = |item, p: Point| at.entry(p).or_default().push(item);
        for (i, w) in sheet.wires.iter().enumerate() {
            add(Item::Wire(i as u32), w.start);
            add(Item::Wire(i as u32), w.end);
        }
        for (i, j) in sheet.junctions.iter().enumerate() {
            add(Item::Junction(i as u32), j.at);
        }
        for (i, &p) in sheet.no_connects.iter().enumerate() {
            add(Item::NoConnect(i as u32), p);
        }
        for (i, &(a, b)) in sheet.bus_entries.iter().enumerate() {
            add(Item::BusEntry(i as u32), a);
            add(Item::BusEntry(i as u32), b);
        }
        pins.iter().flatten().for_each(|p| add(p.spot().1, p.at));
        for (item, p) in named(sheet) {
            add(item, p);
        }
        let mut ends = Self {
            at,
            loose: HashSet::new(),
            wires: vec![],
            entries: vec![],
        };
        ends.loose = named(sheet)
            .filter(|&(i, p)| ends.is_loose(sheet, i, p))
            .map(|n| n.0)
            .collect();
        ends.wires = (0..sheet.wires.len()).map(|i| ends.wire(sheet, i)).collect();
        ends.entries = sheet
            .bus_entries
            .iter()
            .map(|&(a, b)| ends.entry(sheet, a, b))
            .collect();
        ends
    }

    pub fn at(&self, p: Point) -> &[Item] {
        self.at.get(&p).map_or(&[], Vec::as_slice)
    }

    /// Every point where a wire, pin, label or mark ends.
    pub fn all(&self) -> impl Iterator<Item = (Point, &[Item])> {
        self.at.iter().map(|(p, items)| (*p, items.as_slice()))
    }

    /// Whether a label or sheet pin touches nothing.
    pub fn dangles(&self, item: Item) -> bool {
        self.loose.contains(&item)
    }

    fn is_loose(&self, sheet: &Sheet, item: Item, at: Point) -> bool {
        let holds = |i: &Item| {
            let end = matches!(
                i,
                Item::Pin(..) | Item::NoConnect(_) | Item::Label(_) | Item::SheetPin(..)
            );
            end && *i != item
        };
        !self.at(at).iter().any(holds) && !sheet.wires.iter().any(|w| touches(w.start, w.end, at, NEAR))
    }

    fn wire(&self, sheet: &Sheet, n: usize) -> [bool; 2] {
        let wire = &sheet.wires[n];
        let is_bus = |i: u32| sheet.wires[i as usize].kind == WireKind::Bus;
        [wire.start, wire.end].map(|p| {
            let holds = |item: &Item| match *item {
                Item::Wire(i) => i as usize != n && is_bus(i) == is_bus(n as u32),
                Item::Pin(..) => wire.kind == WireKind::Wire,
                _ => true,
            };
            !self.at(p).iter().any(holds)
        })
    }

    /// An entry wants a wire at one end and a bus at the other. With less it is loose at one end.
    fn entry(&self, sheet: &Sheet, start: Point, end: Point) -> [bool; 2] {
        let wire = |i: &Item| matches!(i, Item::Wire(i) if sheet.wires[*i as usize].kind == WireKind::Wire);
        let [wire_first, wire_last] = [start, end].map(|p| self.at(p).iter().any(wire));
        let [bus_first, bus_last] = [start, end].map(|p| bus_at(sheet, p).is_some());
        match () {
            _ if (wire_first && bus_last) || (wire_last && bus_first) => [false, false],
            _ if wire_first || bus_first => [false, true],
            _ if wire_last || bus_last => [true, false],
            _ => [true, true],
        }
    }
}

/// The first bus that runs through a point.
pub(super) fn bus_at(sheet: &Sheet, p: Point) -> Option<usize> {
    let on = |w: &Wire| w.kind == WireKind::Bus && touches(w.start, w.end, p, 0);
    sheet.wires.iter().position(on)
}

/// Labels and sheet pins, with their places.
fn named(sheet: &Sheet) -> impl Iterator<Item = (Item, Point)> {
    let labels = sheet.labels.iter().enumerate();
    let labels = labels.map(|(i, l)| (Item::Label(i as u32), l.at));
    let pins = sheet.children.iter().enumerate().flat_map(|(i, c)| {
        let pins = c.pins.iter().enumerate();
        pins.map(move |(n, p)| (Item::SheetPin(i as u32, n as u32), p.at))
    });
    labels.chain(pins)
}

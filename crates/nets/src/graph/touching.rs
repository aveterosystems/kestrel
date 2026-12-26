//! What meets on one sheet: ends at one point, and labels and junctions on a wire.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::collections::BTreeMap;

use ecad_model::*;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use super::jumpers;
use super::sets::{apart, root_of};
use crate::page::Page;
use crate::symbol::pins;
use crate::{Item, bus};

/// Half the usual width of a bus, which is how near counts as touching it.
const BUS_REACH: Nm = 152_400;
/// How near counts as touching anything else.
const REACH: Nm = 100;

/// The items on one use of a sheet, each with all it is joined to.
pub(super) fn groups(page: Page) -> Vec<Vec<Item>> {
    let sheet = page.sheet();
    let mut ends = Ends::of(page);
    let lines = Lines::new(&sheet.wires);
    let mut edges = jumpers::joined(page, |symbol| ends.place(Item::Pin(symbol, 0)));
    edges.extend(ends.put_labels_on_wires(&sheet.labels, &lines));
    ends.put_junctions_on_wires(&sheet.junctions, &lines);
    for (&(x, y), here) in &ends.at {
        let on_bus = lines.bus_at(Point::new(x, y));
        for (n, &a) in here.iter().enumerate() {
            let joined = here[n + 1..]
                .iter()
                .filter(|&&b| joins(ends.items[a].1, ends.items[b].1, on_bus));
            edges.extend(joined.map(|&b| (a, b)));
        }
    }

    // Always to the lower number, so a group stands where its first item does.
    let mut parents = apart(ends.items.len());
    for (a, b) in edges {
        let (a, b) = (root_of(&mut parents, a), root_of(&mut parents, b));
        parents[a.max(b)] = a.min(b);
    }
    let mut groups: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
    for (i, item) in ends.items.iter().enumerate() {
        groups.entry(root_of(&mut parents, i)).or_default().push(item.0);
    }
    groups.into_values().collect()
}

/// Whether an entry among the items of a wire ends on a bus among those of the other.
pub(super) fn entry_between(sheet: &Sheet, wire: &[Item], bus: &[Item]) -> bool {
    let entries = wire.iter().filter_map(|i| match i {
        Item::BusEntry(e) => sheet.bus_entries.get(*e as usize),
        _ => None,
    });
    let mut ends = entries.flat_map(|&(a, b)| [a, b]);
    ends.any(|end| {
        bus.iter().any(|i| match i {
            Item::Wire(w) => sheet.wires.get(*w as usize).is_some_and(|w| on_bus(w, end)),
            _ => false,
        })
    })
}

/// What stands at a point.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Wire,
    Bus,
    Entry,
    BusLabel,
    /// Joins nothing, as its pin says.
    Never,
    Other,
}

fn joins(a: End, b: End, on_bus: bool) -> bool {
    use End::*;
    match (a, b) {
        (Never, _) | (_, Never) => false,
        (Wire, Bus) | (Bus, Wire) => false,
        (Entry, Entry | Bus | BusLabel) | (Bus | BusLabel, Entry) => false,
        // An entry joins its wire at one end, and at the other only the bus.
        (Entry, _) | (_, Entry) => !on_bus,
        _ => true,
    }
}

#[derive(Default)]
pub(super) struct Ends {
    items: Vec<(Item, End)>,
    /// Places in `items`, by where they stand.
    at: BTreeMap<(Nm, Nm), Vec<usize>>,
}

impl Ends {
    fn add(&mut self, item: Item, end: End, points: &[Point]) {
        for p in points {
            self.at.entry((p.x, p.y)).or_default().push(self.items.len());
        }
        self.items.push((item, end));
    }

    fn place(&self, item: Item) -> Option<usize> {
        self.items.iter().position(|x| x.0 == item)
    }

    /// What ends or stands at a point, in the order of the items.
    pub(super) fn items_at(&self, p: Point) -> impl Iterator<Item = Item> + '_ {
        let here = self.at.get(&(p.x, p.y)).into_iter().flatten();
        here.map(|&n| self.items[n].0)
    }

    /// Wires come first, so their place among the wires is their place among the items.
    pub(super) fn of(page: Page) -> Self {
        let sheet = page.sheet();
        let mut ends = Self::default();
        for (i, w) in sheet.wires.iter().enumerate() {
            let end = if w.kind == WireKind::Bus { End::Bus } else { End::Wire };
            ends.add(Item::Wire(i as u32), end, &[w.start, w.end]);
        }
        for (i, j) in sheet.junctions.iter().enumerate() {
            ends.add(Item::Junction(i as u32), End::Other, &[j.at]);
        }
        for (i, &p) in sheet.no_connects.iter().enumerate() {
            ends.add(Item::NoConnect(i as u32), End::Other, &[p]);
        }
        for (i, &(a, b)) in sheet.bus_entries.iter().enumerate() {
            ends.add(Item::BusEntry(i as u32), End::Entry, &[a, b]);
        }
        for (i, s) in sheet.symbols.iter().enumerate() {
            for (n, p) in pins(sheet, s, page.unit(s)).enumerate() {
                let end = if p.kind == PinKind::NoConnect {
                    End::Never
                } else {
                    End::Other
                };
                ends.add(Item::Pin(i as u32, n as u32), end, &[s.apply(p.at)]);
            }
        }
        for (i, l) in sheet.labels.iter().enumerate() {
            let bus = l.kind == LabelKind::Local && bus::parse(&l.text).is_some();
            let end = if bus { End::BusLabel } else { End::Other };
            ends.add(Item::Label(i as u32), end, &[l.at]);
        }
        for (i, c) in sheet.children.iter().enumerate() {
            for (n, p) in c.pins.iter().enumerate() {
                ends.add(Item::SheetPin(i as u32, n as u32), End::Other, &[p.at]);
            }
        }
        ends
    }

    /// Joins every label to a wire it stands on, a bus if there is one. Where wires cross under a
    /// label, it joins them all.
    fn put_labels_on_wires(&mut self, labels: &[Label], lines: &Lines) -> Vec<(usize, usize)> {
        let first = self.place(Item::Label(0)).unwrap_or(0);
        let mut edges = vec![];
        for (i, l) in labels.iter().enumerate() {
            let on: Vec<usize> = lines
                .near(l.at)
                .into_iter()
                .filter(|&w| runs_by(&lines.wires[w], l.at, REACH))
                .collect();
            if on.len() > 1 {
                self.at.entry((l.at.x, l.at.y)).or_default().extend(&on);
            }
            let bus = on.iter().find(|&&w| lines.wires[w].kind == WireKind::Bus);
            edges.extend(bus.or(on.first()).map(|&w| (first + i, w)));
        }
        edges
    }

    /// Lets every junction meet the wires that go through it.
    fn put_junctions_on_wires(&mut self, junctions: &[Junction], lines: &Lines) {
        for j in junctions {
            let through = lines.near(j.at).into_iter().filter(|&w| {
                let w = &lines.wires[w];
                runs_by(w, j.at, 1) && w.start != j.at && w.end != j.at
            });
            self.at.entry((j.at.x, j.at.y)).or_default().extend(through);
        }
    }
}

type Boxed = GeomWithData<Rectangle<[f64; 2]>, usize>;

/// The wires of a sheet, to find those near a point.
struct Lines<'a> {
    wires: &'a [Wire],
    tree: RTree<Boxed>,
}

impl<'a> Lines<'a> {
    fn new(wires: &'a [Wire]) -> Self {
        let boxed = |(i, w): (usize, &Wire)| {
            let by = if w.kind == WireKind::Bus { bus_reach(w) } else { REACH };
            let r = Rect::around([w.start, w.end]).grown(by);
            let corners = [r.min, r.max].map(|p| [p.x as f64, p.y as f64]);
            Boxed::new(Rectangle::from_corners(corners[0], corners[1]), i)
        };
        Self {
            wires,
            tree: RTree::bulk_load(wires.iter().enumerate().map(boxed).collect()),
        }
    }

    fn near(&self, p: Point) -> Vec<usize> {
        let at = AABB::from_point([p.x as f64, p.y as f64]);
        let mut found: Vec<usize> = self.tree.locate_in_envelope_intersecting(at).map(|b| b.data).collect();
        found.sort_unstable();
        found
    }

    fn bus_at(&self, p: Point) -> bool {
        self.near(p).into_iter().any(|w| on_bus(&self.wires[w], p))
    }
}

fn on_bus(w: &Wire, p: Point) -> bool {
    w.kind == WireKind::Bus && runs_by(w, p, bus_reach(w))
}

fn bus_reach(bus: &Wire) -> Nm {
    BUS_REACH.max(bus.width / 2) + REACH
}

fn runs_by(w: &Wire, p: Point, by: Nm) -> bool {
    touches(w.start, w.end, p, by)
}

/// Whether `p` is on the line from `start` to `end`, or no more than `by` off it.
pub fn touches(start: Point, end: Point, p: Point, by: Nm) -> bool {
    let (dx, dy) = ((end.x - start.x) as f64, (end.y - start.y) as f64);
    let (x, y) = ((p.x - start.x) as f64, (p.y - start.y) as f64);
    let long = dx * dx + dy * dy;
    let t = if long == 0.0 {
        0.0
    } else {
        ((x * dx + y * dy) / long).clamp(0.0, 1.0)
    };
    (x - t * dx).hypot(y - t * dy) <= by as f64
}

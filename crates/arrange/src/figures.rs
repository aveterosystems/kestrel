//! How easy a sheet is to read, in figures.
//!
//! What counts is what H. C. Purchase, "Which aesthetic has the greatest effect on human understanding?" (Graph
//! Drawing 1997) found to matter to readers: crossings first, then bends. The length of wires and what lies on
//! something else are counted as well.

use std::collections::{BTreeMap, HashMap, HashSet};

use ecad_model::*;
use ecad_nets::{Item, Nets, Page, pins, touches};

use crate::drawing::Figures;
use crate::layout::{body_rooms, field_rooms};
use crate::symbols::{extent, label_room};

/// How far a text or a label may reach into something else before anybody sees it.
const TOUCH: Nm = 50_000;
/// The same for a body, as the corners around round and slanted ones are empty.
const CORNER: Nm = 400_000;

/// The figures of one use of a sheet, a place in [`Schematic::instances`]. Without such a use all are zero.
pub fn figures(schematic: &Schematic, nets: &Nets, instance: usize) -> Figures {
    let Some(page) = Page::new(schematic, instance) else {
        return Figures::default();
    };
    let wires: Vec<&Wire> = page.sheet().wires.iter().filter(|w| w.kind == WireKind::Wire).collect();
    let length = |w: &&Wire| w.start.distance(w.end) as Nm;
    let mut figures = Figures {
        crossings: crossings(&wires, page.sheet()),
        wire_length: wires.iter().map(length).sum(),
        bends: bends(&wires, &page),
        overlaps: overlaps(&wires, &page),
        ..Figures::default()
    };
    count_joins(&mut figures, &page, nets);
    figures
}

/// Whether two wires cross between their ends.
fn cross_at(a: &Wire, b: &Wire) -> Option<Point> {
    let (level, upright) = match (a.start.y == a.end.y, b.start.y == b.end.y) {
        (true, false) => (a, b),
        (false, true) => (b, a),
        _ => return None,
    };
    let at = Point::new(upright.start.x, level.start.y);
    let inside = |from: Nm, to: Nm, v: Nm| from.min(to) < v && v < from.max(to);
    let crosses = upright.start.x == upright.end.x
        && inside(level.start.x, level.end.x, at.x)
        && inside(upright.start.y, upright.end.y, at.y);
    crosses.then_some(at)
}

fn crossings(wires: &[&Wire], sheet: &Sheet) -> usize {
    let dots: HashSet<Point> = sheet.junctions.iter().map(|j| j.at).collect();
    let pairs = wires
        .iter()
        .enumerate()
        .flat_map(|(n, a)| wires[..n].iter().map(move |b| (a, b)));
    let places = pairs
        .filter_map(|(a, b)| cross_at(a, b))
        .filter(|at| !dots.contains(at));
    places.collect::<HashSet<Point>>().len()
}

/// Corners where just two wires meet and nothing else is joined.
fn bends(wires: &[&Wire], page: &Page) -> usize {
    let mut ends: HashMap<Point, Vec<&Wire>> = HashMap::new();
    for wire in wires {
        ends.entry(wire.start).or_default().push(wire);
        ends.entry(wire.end).or_default().push(wire);
    }
    let sheet = page.sheet();
    let symbols = sheet.symbols.iter();
    let pins = symbols.flat_map(|s| pins(sheet, s, page.unit(s)).map(|pin| s.apply(pin.at)));
    pins.for_each(|at| drop(ends.remove(&at)));
    let is_level = |w: &Wire| w.start.y == w.end.y;
    let is_bend = |here: &&Vec<&Wire>| matches!(here[..], [a, b] if is_level(a) != is_level(b));
    ends.values().filter(is_bend).count()
}

/// The room of everything that should lie free, by the thing it is part of.
pub(crate) fn rooms(page: &Page) -> Vec<Vec<Rect>> {
    let sheet = page.sheet();
    let mut all: Vec<Vec<Rect>> = Vec::new();
    for symbol in sheet.symbols.iter() {
        let bodies = body_rooms(page, symbol).into_iter().map(|room| shrunk(room, CORNER));
        all.push(
            bodies
                .chain(field_rooms(symbol).map(|room| shrunk(room, TOUCH)))
                .collect(),
        );
    }
    all.extend(
        sheet
            .labels
            .iter()
            .filter(|l| l.kind != LabelKind::Directive)
            .map(|l| vec![label_box(l)]),
    );
    let texts = sheet.texts.iter().filter(|t| t.visible && t.boxed.is_none());
    all.extend(texts.map(|t| vec![shrunk(extent(&t.text, t.at, t.angle, &t.style), TOUCH)]));
    all
}

/// What of a label nothing else may reach into. It stands on its wire without touching it.
pub(crate) fn label_box(label: &Label) -> Rect {
    shrunk(label_room(label), TOUCH)
}

fn shrunk(r: Rect, most: Nm) -> Rect {
    let by = |from: Nm, to: Nm| most.min((to - from) / 3);
    let by = Point::new(by(r.min.x, r.max.x), by(r.min.y, r.max.y));
    Rect {
        min: r.min + by,
        max: r.max - by,
    }
}

fn overlaps(wires: &[&Wire], page: &Page) -> usize {
    let rooms = rooms(page);
    let meets = |a: &[Rect], b: &[Rect]| a.iter().any(|a| b.iter().any(|b| a.intersects(b)));
    let pairs = rooms.iter().enumerate();
    let pairs = pairs
        .map(|(n, a)| rooms[..n].iter().filter(|b| meets(a, b)).count())
        .sum::<usize>();
    let ends = pins_of(page);
    let runs_through = |w: &&&Wire| {
        let wire = between_pins(w, &ends);
        rooms
            .iter()
            .flatten()
            .any(|room| room.intersects(&wire) && is_level_or_upright(w))
    };
    pairs + wires.iter().filter(runs_through).count() + marks_on_texts(page)
}

/// No-connect marks with a text or a label on them. The pins that they are on touch them anyway.
fn marks_on_texts(page: &Page) -> usize {
    let sheet = page.sheet();
    let fields = sheet.symbols.iter().flat_map(field_rooms);
    let texts: Vec<Rect> = fields
        .chain(sheet.labels.iter().map(label_room))
        .map(|r| shrunk(r, TOUCH))
        .collect();
    marks(page)
        .filter(|mark| texts.iter().any(|text| text.intersects(mark)))
        .count()
}

/// The room of the no-connect marks.
pub(crate) fn marks(page: &Page) -> impl Iterator<Item = Rect> {
    let marks = page.sheet().no_connects.iter();
    marks.map(|&at| Rect::around([at]).grown(MM / 2))
}

/// The room of the wires, without what is close to their pins.
pub(crate) fn runs(page: &Page, pins: &HashSet<Point>) -> impl Iterator<Item = Rect> {
    let wires = page.sheet().wires.iter().filter(|wire| wire.kind == WireKind::Wire);
    wires.map(|wire| between_pins(wire, pins))
}

/// The places of all pins.
pub(crate) fn pins_of(page: &Page) -> HashSet<Point> {
    let symbols = page.sheet().symbols.iter();
    symbols
        .flat_map(|s| pins(page.sheet(), s, page.unit(s)).map(|pin| s.apply(pin.at)))
        .collect()
}

/// A wire without the last bit before a pin, as some symbols begin right at their pins.
fn between_pins(wire: &Wire, pins: &HashSet<Point>) -> Rect {
    let way = wire.end - wire.start;
    let last = |v: Nm| (v / 2).clamp(-MM, MM);
    let bit = Point::new(last(way.x), last(way.y));
    let start = if pins.contains(&wire.start) {
        wire.start + bit
    } else {
        wire.start
    };
    let end = if pins.contains(&wire.end) {
        wire.end - bit
    } else {
        wire.end
    };
    Rect::around([start, end])
}

fn is_level_or_upright(w: &Wire) -> bool {
    w.start.x == w.end.x || w.start.y == w.end.y
}

/// Counts how the pins of each net are joined: by wires, or by a name that stands in several places.
fn count_joins(figures: &mut Figures, page: &Page, nets: &Nets) {
    let sheet = page.sheet();
    let pieces = Pieces::of(page);
    for group in nets
        .groups()
        .iter()
        .filter(|g| g.instance as usize == page.instance && !g.bus)
    {
        let mut pins: BTreeMap<usize, usize> = BTreeMap::new();
        let mut supplies = 0;
        for item in &group.items {
            let Item::Pin(n, k) = *item else { continue };
            let symbol = &sheet.symbols[n as usize];
            if symbol.def.and_then(|d| sheet.library.get(d)).is_some_and(|d| d.power) {
                supplies += 1;
                continue;
            }
            let pin = ecad_nets::pins(sheet, symbol, page.unit(symbol)).nth(k as usize);
            if let Some(piece) = pin.and_then(|pin| pieces.at(symbol.apply(pin.at))) {
                *pins.entry(piece).or_default() += 1;
            }
        }
        figures.joins += pins.values().map(|n| n - 1).sum::<usize>();
        let by_name = pins.len().saturating_sub(1);
        if supplies > 0 {
            figures.by_supply += by_name;
        } else {
            figures.by_label += by_name;
        }
    }
}

/// Pieces of wire that touch, whatever they are called.
struct Pieces {
    of: HashMap<Point, usize>,
}

impl Pieces {
    fn of(page: &Page) -> Self {
        let sheet = page.sheet();
        let mut places: Vec<Point> = sheet.junctions.iter().map(|j| j.at).collect();
        places.extend(sheet.labels.iter().map(|l| l.at));
        let mut of: HashMap<Point, usize> = HashMap::new();
        let mut parents: Vec<usize> = (0..sheet.wires.len()).collect();
        for symbol in sheet.symbols.iter() {
            for pin in pins(sheet, symbol, page.unit(symbol)) {
                let next = parents.len();
                parents.push(next);
                of.entry(symbol.apply(pin.at)).or_insert(next);
            }
        }
        for (n, wire) in sheet.wires.iter().enumerate() {
            let inside = places.iter().filter(|p| touches(wire.start, wire.end, **p, 0));
            for &at in [wire.start, wire.end].iter().chain(inside) {
                let other = *of.entry(at).or_insert(n);
                let (a, b) = (root(&parents, other), root(&parents, n));
                parents[a.max(b)] = a.min(b);
            }
        }
        of.values_mut().for_each(|n| *n = root(&parents, *n));
        Self { of }
    }

    fn at(&self, at: Point) -> Option<usize> {
        self.of.get(&at).copied()
    }
}

fn root(parents: &[usize], mut n: usize) -> usize {
    while parents[n] != n {
        n = parents[n];
    }
    n
}

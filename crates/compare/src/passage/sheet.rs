//! One sheet of a schematic on its way from one state to another.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

use super::growing::{Growth, Piece, grow};
use super::{NETS, PARTS, Span, TRAVEL, beat, eased, part_way};

/// How a sheet gets from one state to the next.
pub struct SheetPassage {
    after: Arc<Sheet>,
    /// By their place in the later list: where each comes from, unless it is new, and when.
    symbols: HashMap<usize, (Option<Point>, Span)>,
    wires: HashMap<usize, Growth>,
    /// When each new thing comes that sits on a wire.
    junctions: HashMap<usize, f64>,
    labels: HashMap<usize, f64>,
    no_connects: HashMap<usize, f64>,
    seconds: f64,
}

impl SheetPassage {
    /// `None` when there is nothing to watch: no symbol moves or is new, and no wire is drawn.
    pub fn new(before: &Sheet, after: &Arc<Sheet>) -> Option<Self> {
        let (symbols, placed) = symbols(before, after);
        let wires = wires(before, after, placed);
        if symbols.is_empty() && wires.pieces.is_empty() {
            return None;
        }
        let junctions = after.junctions.iter().map(|junction| junction.at);
        let junctions = wires.over(before.junctions.iter().map(|junction| junction.at), junctions);
        let name = |label: &Label| (label.at, label.text.clone());
        let old: HashSet<_> = before.labels.iter().map(name).collect();
        let new = after
            .labels
            .iter()
            .enumerate()
            .filter(|(_, label)| !old.contains(&name(label)));
        let labels = new.map(|(n, label)| (n, wires.when(label.at))).collect();
        let no_connects = wires.over(before.no_connects.iter().copied(), after.no_connects.iter().copied());
        let settled = symbols.values().map(|(_, span)| span.end()).fold(0., f64::max);
        Some(Self {
            after: after.clone(),
            seconds: settled.max(wires.end),
            symbols,
            wires: wires.pieces,
            junctions,
            labels,
            no_connects,
        })
    }

    /// How long it takes.
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    /// The sheet after so many seconds.
    pub fn at(&self, at: f64) -> Sheet {
        let after = &self.after;
        let is_there = |from: Option<&f64>| from.is_none_or(|from| at >= *from);
        let symbols = after.symbols.iter().enumerate();
        let symbols = symbols.filter_map(|(n, symbol)| match self.symbols.get(&n) {
            None => Some(symbol.clone()),
            Some((None, span)) => (at >= span.from).then(|| symbol.clone()),
            Some((Some(from), span)) => Some(moved(symbol, part_way(*from, symbol.place.at, eased(span.done(at))))),
        });
        let wires = after.wires.iter().enumerate();
        let wires = wires.filter_map(|(n, wire)| match self.wires.get(&n) {
            None => Some(wire.clone()),
            Some(growth) => grown(wire, *growth, at),
        });
        let crosses = 0..after.no_connects.len();
        let crosses: Vec<usize> = crosses.filter(|n| is_there(self.no_connects.get(n))).collect();
        Sheet {
            symbols: Arc::new(symbols.collect()),
            wires: Arc::new(wires.collect()),
            junctions: Arc::new(those(&after.junctions, |n| is_there(self.junctions.get(&n)))),
            labels: Arc::new(those(&after.labels, |n| is_there(self.labels.get(&n)))),
            no_connect_sources: Arc::new(those(&after.no_connect_sources, |n| crosses.contains(&n))),
            no_connects: Arc::new(crosses.iter().map(|n| after.no_connects[*n]).collect()),
            ..Sheet::clone(after)
        }
    }
}

/// The new wires, and when each place on them is reached.
struct Wires<'a> {
    sheet: &'a Sheet,
    pieces: HashMap<usize, Growth>,
    reached: HashMap<Point, f64>,
    from: f64,
    end: f64,
}

impl Wires<'_> {
    /// When a wire gets to a place, and where none does, when the first sets out.
    fn when(&self, at: Point) -> f64 {
        let passes = |n: &usize| {
            let wire = &self.sheet.wires[*n];
            Rect::around([wire.start, wire.end]).contains(at)
        };
        let passing = || {
            self.pieces
                .iter()
                .find(|(n, _)| passes(n))
                .map(|(_, growth)| growth.span.end())
        };
        self.reached.get(&at).copied().or_else(passing).unwrap_or(self.from)
    }

    /// Those points that weren't there before, by their place in the list, with when a wire gets to each.
    fn over(&self, before: impl Iterator<Item = Point>, after: impl Iterator<Item = Point>) -> HashMap<usize, f64> {
        let old: HashSet<Point> = before.collect();
        let new = after.enumerate().filter(|(_, at)| !old.contains(at));
        new.map(|(n, at)| (n, self.when(at))).collect()
    }
}

/// Where each symbol that moves or is new comes from and when, and when all are in place.
fn symbols(before: &Sheet, after: &Sheet) -> (HashMap<usize, (Option<Point>, Span)>, f64) {
    let name = |symbol: &Symbol| {
        let reference = symbol.properties.iter().find(|property| &*property.name == "Reference");
        (reference.map(|property| property.text.text.clone()), symbol.unit)
    };
    let by_uuid: HashMap<&str, &Symbol> = before.symbols.iter().map(|s| (&*s.uuid, s)).collect();
    let by_name: HashMap<_, &Symbol> = before.symbols.iter().map(|s| (name(s), s)).collect();
    let was = |symbol: &Symbol| {
        by_uuid
            .get(&*symbol.uuid)
            .or_else(|| by_name.get(&name(symbol)))
            .copied()
    };
    let mut found = vec![];
    for (n, symbol) in after.symbols.iter().enumerate() {
        let was = was(symbol);
        if was.is_none_or(|was| was.place != symbol.place || was.mirror != symbol.mirror) {
            found.push((n, was.map(|was| was.place.at)));
        }
    }
    // As the sheet is read, from the left and down.
    found.sort_by_key(|(n, _)| (after.symbols[*n].place.at.x, after.symbols[*n].place.at.y));
    let beat = beat(found.len(), PARTS);
    let mut last = 0.;
    let timed = found.into_iter().enumerate().map(|(turn, (n, from))| {
        let takes = if from.is_some() { TRAVEL } else { 0. };
        let span = Span {
            from: turn as f64 * beat,
            takes,
        };
        // Wires set out while the last symbols settle.
        last = span.from + takes * 0.7;
        (n, (from, span))
    });
    let timed = timed.collect();
    (timed, last)
}

fn wires<'a>(before: &Sheet, after: &'a Sheet, from: f64) -> Wires<'a> {
    let key = |wire: &Wire| {
        (
            wire.start.min(wire.end),
            wire.start.max(wire.end),
            wire.kind == WireKind::Bus,
        )
    };
    let old: HashSet<_> = before.wires.iter().map(key).collect();
    let new = after
        .wires
        .iter()
        .enumerate()
        .filter(|(_, wire)| !old.contains(&key(wire)));
    let new: Vec<usize> = new.map(|(n, _)| n).collect();
    let ends: Vec<[Point; 2]> = new
        .iter()
        .map(|n| [after.wires[*n].start, after.wires[*n].end])
        .collect();
    let nets = joined(&ends);
    let pieces = ends.iter().zip(&nets).map(|(ends, net)| Piece {
        ends: *ends,
        long: ends[0].distance(ends[1]),
        net: *net,
    });
    let pieces: Vec<Piece<usize>> = pieces.collect();
    let count = nets.iter().collect::<HashSet<_>>().len();
    let grown = grow(&pieces, from, beat(count, NETS));
    Wires {
        sheet: after,
        pieces: new.into_iter().zip(grown.pieces).collect(),
        reached: grown.reached,
        from,
        end: grown.end,
    }
}

/// A number for each wire that all have in common that it is joined to.
fn joined(ends: &[[Point; 2]]) -> Vec<usize> {
    let mut at: HashMap<Point, Vec<usize>> = HashMap::new();
    for (n, ends) in ends.iter().enumerate() {
        ends.iter().for_each(|end| at.entry(*end).or_default().push(n));
    }
    let mut nets = vec![usize::MAX; ends.len()];
    for start in 0..ends.len() {
        let mut next = vec![start];
        while let Some(n) = next.pop() {
            if nets[n] == usize::MAX {
                nets[n] = start;
                next.extend(ends[n].iter().flat_map(|end| &at[end]));
            }
        }
    }
    nets
}

/// A symbol somewhere else. Its texts have places of their own on the sheet and go with it.
fn moved(symbol: &Symbol, to: Point) -> Symbol {
    let mut symbol = symbol.clone();
    let by = to - symbol.place.at;
    symbol.place.at = to;
    symbol
        .properties
        .iter_mut()
        .for_each(|property| property.text.at = property.text.at + by);
    symbol
}

fn grown(wire: &Wire, growth: Growth, at: f64) -> Option<Wire> {
    let done = growth.span.done(at);
    let (from, to) = match growth.is_backwards {
        true => (wire.end, wire.start),
        false => (wire.start, wire.end),
    };
    let mut wire = wire.clone();
    if done < 1. {
        (wire.start, wire.end) = (from, part_way(from, to, done));
    }
    (done > 0.).then_some(wire)
}

fn those<T: Clone>(all: &[T], is_there: impl Fn(usize) -> bool) -> Vec<T> {
    let there = all.iter().enumerate().filter(|(n, _)| is_there(*n));
    there.map(|(_, one)| one.clone()).collect()
}

//! Taking parts and pins off the wires, with what only served them.
//!
//! From each pin that comes loose the wires are followed for as long as they lead nowhere else. What is left where
//! others still need it stays as it is.

use std::collections::{BTreeSet, HashMap, HashSet};

use ecad_edit::schematic::{Command, Outcome, SheetItem};
use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page, pins, touches};

use crate::Error;

/// The schematic with some pins loose.
pub(crate) struct Loose {
    pub schematic: Schematic,
    /// What led there.
    pub steps: Vec<(Command, Outcome)>,
    /// The places of the chosen symbols on the sheet as it is now.
    pub chosen: Vec<usize>,
    /// Symbols that have to be drawn again since others are joined where a pin of theirs was cut.
    pub stuck: BTreeSet<usize>,
}

/// Takes the `chosen` symbols and the `cut` pins, both by their places on the sheet, off their wires, and `titles` off
/// the sheet. The pins that are `joined` later lose their no-connect marks.
pub(crate) fn loosen(
    page: &Page,
    nets: &Nets,
    chosen: &BTreeSet<usize>,
    cut: &BTreeSet<(usize, usize)>,
    joined: &[(usize, usize)],
    titles: &[usize],
) -> Result<Loose, Error> {
    let mut sheet = Loosening::new(page, nets, chosen, cut);
    let joined = joined
        .iter()
        .filter_map(|&(symbol, pin)| pin_places(page, symbol).nth(pin));
    joined.for_each(|at| sheet.unmark(at));
    let free: Vec<Point> = sheet.free.iter().copied().collect();
    free.iter().for_each(|&at| sheet.follow(at));
    sheet.drop_empty_groups();
    sheet.gone.extend(titles.iter().map(|&title| Item::Text(title as u32)));
    let is_stuck = |&(symbol, pin): &(usize, usize)| {
        let at = pin_places(page, symbol).nth(pin);
        (!chosen.contains(&symbol) && at.is_some_and(|at| sheet.is_held(at))).then_some(symbol)
    };
    let stuck = cut.iter().filter_map(is_stuck).collect();
    let number = page.schematic.instances[page.instance].sheet as u32;
    let gone: Vec<SheetItem> = sheet
        .gone
        .iter()
        .map(|&item| SheetItem { sheet: number, item })
        .collect();
    let mut loose = Loose {
        schematic: page.schematic.clone(),
        steps: Vec::new(),
        chosen: chosen.iter().copied().collect(),
        stuck,
    };
    let ends = sheet.ends;
    if !gone.is_empty() {
        loose.take(number, Command::Delete { items: gone })?;
    }
    for (from, to) in ends {
        let wires = &loose.schematic.sheets[number as usize].wires;
        let is_it = |wire: &Wire| [from, to].iter().all(|&at| touches(wire.start, wire.end, at, 0));
        // It may be gone as a whole by now.
        if let Some(n) = wires.iter().position(is_it) {
            let wire = SheetItem {
                sheet: number,
                item: Item::Wire(n as u32),
            };
            loose.take(number, Command::BreakWire { wire, from, to })?;
        }
    }
    Ok(loose)
}

impl Loose {
    fn take(&mut self, sheet: u32, command: Command) -> Result<(), Error> {
        let outcome = command.on(&self.schematic)?;
        let now = |&n: &usize| {
            let item = Item::Symbol(n as u32);
            match outcome.change.follow(SheetItem { sheet, item })?.item {
                Item::Symbol(n) => Some(n as usize),
                _ => None,
            }
        };
        self.chosen = self.chosen.iter().filter_map(now).collect();
        self.schematic = outcome.schematic.clone();
        self.steps.push((command, outcome));
        Ok(())
    }
}

fn pin_places<'a>(page: &'a Page, symbol: usize) -> impl Iterator<Item = Point> + 'a {
    let sheet = page.sheet();
    let symbol = sheet.symbols.get(symbol).into_iter();
    symbol.flat_map(move |s| pins(sheet, s, page.unit(s)).map(|pin| s.apply(pin.at)))
}

struct Loosening<'a> {
    page: &'a Page<'a>,
    nets: &'a Nets,
    /// Where pins come loose.
    free: BTreeSet<Point>,
    /// Pins of parts and sheets that stay, and what else holds a wire.
    held: HashSet<Point>,
    /// Labels and the symbols of supplies, which are there for others.
    names: HashMap<Point, Vec<Item>>,
    /// The nets that chosen parts stay on, so that a label for the sheet above is drawn again.
    drawn: HashSet<Net>,
    gone: BTreeSet<Item>,
    /// Ends of wires that stay, from where a pin comes loose to the first place where others are joined.
    ends: Vec<(Point, Point)>,
}

impl<'a> Loosening<'a> {
    fn new(page: &'a Page<'a>, nets: &'a Nets, chosen: &BTreeSet<usize>, cut: &BTreeSet<(usize, usize)>) -> Self {
        let sheet = page.sheet();
        let mut own = Self {
            page,
            nets,
            free: BTreeSet::new(),
            held: HashSet::new(),
            names: HashMap::new(),
            drawn: HashSet::new(),
            gone: BTreeSet::new(),
            ends: Vec::new(),
        };
        for (n, symbol) in sheet.symbols.iter().enumerate() {
            let is_name = symbol.def.and_then(|d| sheet.library.get(d)).is_some_and(|d| d.power);
            for (k, pin) in pins(sheet, symbol, page.unit(symbol)).enumerate() {
                let at = symbol.apply(pin.at);
                if chosen.contains(&n) || cut.contains(&(n, k)) {
                    own.free.insert(at);
                    let net = nets.net(page.instance, Item::Pin(n as u32, k as u32));
                    own.drawn.extend(net.filter(|_| !cut.contains(&(n, k))));
                } else if is_name && pin.kind == PinKind::PowerIn {
                    own.names.entry(at).or_default().push(Item::Symbol(n as u32));
                } else {
                    own.held.insert(at);
                }
            }
        }
        for (n, label) in sheet.labels.iter().enumerate() {
            if label.kind == LabelKind::Directive {
                own.held.insert(label.at);
            } else {
                own.names.entry(label.at).or_default().push(Item::Label(n as u32));
            }
        }
        let pins = sheet.children.iter().flat_map(|c| &c.pins).map(|pin| pin.at);
        own.held
            .extend(pins.chain(sheet.bus_entries.iter().flat_map(|e| [e.0, e.1])));
        own
    }

    fn wires_at(&self, at: Point) -> impl Iterator<Item = (usize, &'a Wire)> {
        let wires = self.page.sheet().wires.iter().enumerate();
        wires.filter(move |(n, w)| !self.gone.contains(&Item::Wire(*n as u32)) && touches(w.start, w.end, at, 0))
    }

    /// Whether something other than names is joined at a place.
    fn is_held(&self, at: Point) -> bool {
        self.held.contains(&at) || self.wires_at(at).next().is_some()
    }

    /// Takes away what leads to a place and nowhere else.
    fn follow(&mut self, mut at: Point) {
        loop {
            if self.held.contains(&at) {
                return;
            }
            let wires: Vec<(usize, &Wire)> = self.wires_at(at).collect();
            let names = self.names.get(&at).cloned().unwrap_or_default();
            match wires[..] {
                [] => {
                    let gone = names.into_iter().filter(|&name| self.may_go(name)).collect::<Vec<_>>();
                    self.gone.extend(gone);
                    self.unmark(at);
                    return;
                }
                // shortcut: what is left between two places where only loose pins were joined stays, follow those too
                // once such stubs are seen.
                [(n, wire)] if (wire.start == at || wire.end == at) && names.is_empty() => {
                    if let Some(first) = self.first_joined(wire, at) {
                        self.ends.push((at, first));
                        return;
                    }
                    self.gone.insert(Item::Wire(n as u32));
                    at = if wire.start == at { wire.end } else { wire.start };
                }
                _ => return,
            }
        }
    }

    /// Takes away the no-connect mark at a place.
    fn unmark(&mut self, at: Point) {
        let crosses = self.page.sheet().no_connects.iter().enumerate();
        let here = crosses.filter(|(_, p)| **p == at);
        self.gone.extend(here.map(|(n, _)| Item::NoConnect(n as u32)));
    }

    /// The first place after an end of a wire where something is joined to it, but for its other end.
    fn first_joined(&self, wire: &Wire, end: Point) -> Option<Point> {
        let inside = |p: &Point| *p != wire.start && *p != wire.end && touches(wire.start, wire.end, *p, 0);
        let dots = self.page.sheet().junctions.iter().map(|j| j.at);
        let all = dots.chain(self.names.keys().copied()).chain(self.held.iter().copied());
        all.filter(inside)
            .min_by(|a, b| a.distance(end).total_cmp(&b.distance(end)))
    }

    /// A label that joins the sheet above stays unless its net is drawn again.
    fn may_go(&self, name: Item) -> bool {
        let Item::Label(n) = name else { return true };
        let is_up = matches!(self.page.sheet().labels[n as usize].kind, LabelKind::Hierarchical(_));
        let net = self.nets.net(self.page.instance, name);
        !is_up || net.is_some_and(|net| self.drawn.contains(&net))
    }

    /// Takes away wires and names that joined nothing but pins that came loose.
    fn drop_empty_groups(&mut self) {
        let sheet = self.page.sheet();
        for group in self
            .nets
            .groups()
            .iter()
            .filter(|g| g.instance as usize == self.page.instance)
        {
            let places = |item: &Item| self.places(*item);
            let mut touched = group.items.iter().flat_map(places);
            if group.bus || !touched.any(|at| self.free.contains(&at)) {
                continue;
            }
            // One name can stand for wires in several places, so each piece is looked at by itself.
            let left: Vec<Item> = group.items.iter().copied().filter(|i| !self.gone.contains(i)).collect();
            if left.iter().flat_map(places).any(|at| self.held.contains(&at)) {
                continue;
            }
            let is_plain = |item: &Item| match item {
                Item::Wire(_) | Item::Junction(_) | Item::NoConnect(_) => true,
                Item::Label(n) => sheet.labels[*n as usize].kind != LabelKind::Directive && self.may_go(*item),
                _ => false,
            };
            let names = left.iter().filter_map(|item| match item {
                Item::Pin(n, _) => Some(Item::Symbol(*n)),
                _ => None,
            });
            let names = names.filter(|n| self.names.values().flatten().any(|name| name == n));
            let more: Vec<Item> = left.iter().copied().filter(|i| is_plain(i)).chain(names).collect();
            self.gone.extend(more);
        }
    }

    /// Where an item joins others.
    fn places(&self, item: Item) -> Vec<Point> {
        let sheet = self.page.sheet();
        match item {
            Item::Pin(n, k) => pin_places(self.page, n as usize).skip(k as usize).take(1).collect(),
            Item::Wire(n) => sheet.wires.get(n as usize).map_or(vec![], |w| vec![w.start, w.end]),
            Item::Label(n) => sheet.labels.get(n as usize).map_or(vec![], |l| vec![l.at]),
            Item::BusEntry(n) => sheet.bus_entries.get(n as usize).map_or(vec![], |e| vec![e.0, e.1]),
            Item::SheetPin(n, k) => {
                let child = sheet.children.get(n as usize);
                child
                    .and_then(|c| c.pins.get(k as usize))
                    .map_or(vec![], |p| vec![p.at])
            }
            _ => vec![],
        }
    }
}

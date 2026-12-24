//! Finds what is joined, and names it.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp and eeschema/sch_connection.cpp, and the
//! default names of pins from eeschema/sch_pin.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use ecad_model::*;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use crate::bus::{self, Bus, escape, unescape};
use crate::words::{Owner, Page, pins, stacked};
use crate::{Group, Item, Net, jumpers, property};

/// A group, before nets have their numbers.
pub(crate) struct Found {
    pub group: Group,
    pub name: String,
    /// The names of the nets a bus carries.
    pub members: Vec<String>,
}

pub(crate) fn build(schematic: &Schematic) -> Vec<Found> {
    let mut g = Graph::new(schematic);
    let mut loose = vec![];
    for instance in 0..schematic.instances.len() {
        if let Some(page) = Page::new(schematic, instance) {
            g.read(page, &mut loose);
        }
    }
    g.index_names();
    g.add_bus_members();
    g.join_names();
    g.join_sheets();
    g.join_buses();
    g.finish(loose)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    None,
    Pin,
    SheetPin,
    Hierarchical,
    Local,
    /// A power symbol that only counts on its own sheet.
    LocalPower,
    GlobalPower,
    Global,
}

/// Something that can give a net its name.
#[derive(Clone)]
struct Driver {
    item: Item,
    rank: Rank,
    name: String,
    /// The name if nothing else is on the net.
    alone: Option<String>,
    /// Goes before others of its rank: outputs of sheets, and pins of power symbols.
    first: bool,
    /// What a bus label carries, once it has named a bus.
    carries: Option<HashSet<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Net,
    Vector,
    Group,
}

/// KiCad's SCH_CONNECTION: a name, and what it is made of.
#[derive(Clone, Debug)]
struct Conn {
    kind: Kind,
    /// The sheet that gave the name.
    sheet: usize,
    path: Rc<str>,
    /// Whether the name belongs to its sheet and so starts with its path.
    pathed: bool,
    name: String,
    prefix: String,
    suffix: String,
    local: String,
    local_prefix: String,
    bus_prefix: String,
    /// The place in a vector.
    index: Option<usize>,
    members: Vec<Conn>,
    short: String,
    full: String,
}

type Aliases<'a> = HashMap<&'a str, &'a [Arc<str>]>;

impl Conn {
    fn new(sheet: usize, path: &Rc<str>, pathed: bool) -> Self {
        Self {
            kind: Kind::Net,
            sheet,
            path: path.clone(),
            pathed,
            name: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            local: String::new(),
            local_prefix: String::new(),
            bus_prefix: String::new(),
            index: None,
            members: vec![],
            short: String::new(),
            full: String::new(),
        }
    }

    fn is_bus(&self) -> bool {
        self.kind != Kind::Net
    }

    fn renew(&mut self) {
        self.short = format!("{}{}{}", self.prefix, self.name, self.suffix);
        self.full = if self.pathed {
            format!("{}{}", self.path, self.short)
        } else {
            self.short.clone()
        };
    }

    fn whole_local(&self) -> String {
        format!("{}{}{}", self.local_prefix, self.local, self.suffix)
    }

    fn set(&mut self, label: &str, aliases: &Aliases, depth: u32) {
        self.name = label.to_owned();
        self.local = label.to_owned();
        self.local_prefix = self.prefix.clone();
        self.members.clear();
        self.kind = Kind::Net;
        // Buses inside buses inside buses only come from damaged files.
        match bus::parse(label).filter(|_| depth < 4) {
            None => {}
            Some(Bus::Vector(names)) => {
                self.kind = Kind::Vector;
                for (i, name) in names.into_iter().enumerate() {
                    let mut m = Self::new(self.sheet, &self.path, self.pathed);
                    m.prefix = self.prefix.clone();
                    m.local_prefix = self.prefix.clone();
                    m.local = name.clone();
                    m.name = name;
                    m.index = Some(i);
                    m.renew();
                    self.members.push(m);
                }
            }
            Some(Bus::Group(prefix, names)) => {
                self.kind = Kind::Group;
                let dotted = if prefix.is_empty() {
                    String::new()
                } else {
                    format!("{prefix}.")
                };
                self.bus_prefix = prefix;
                for name in names {
                    let alias = aliases
                        .get(name.as_str())
                        .map(|a| a.iter().map(|m| escape(m)).collect());
                    for name in alias.unwrap_or_else(|| vec![name]) {
                        let mut m = Self::new(self.sheet, &self.path, self.pathed);
                        m.prefix = dotted.clone();
                        m.set(&name, aliases, depth + 1);
                        self.members.push(m);
                    }
                }
            }
        }
        self.renew();
    }

    /// Takes on another name, and keeps what the thing was called here.
    fn become_(&mut self, o: &Conn) {
        let was = self.kind;
        self.kind = o.kind;
        self.sheet = o.sheet;
        self.path = o.path.clone();
        self.pathed = o.pathed;
        self.name = o.name.clone();
        if self.local.is_empty() {
            self.local = o.local.clone();
            self.local_prefix = o.prefix.clone();
        }
        self.prefix = o.prefix.clone();
        self.suffix = o.suffix.clone();
        if o.is_bus() {
            if was != o.kind || self.members.is_empty() {
                self.members = o.members.clone();
            } else if was == Kind::Vector {
                for (m, o) in self.members.iter_mut().zip(&o.members) {
                    m.become_(o);
                }
            } else {
                for m in &mut self.members {
                    if let Some(o) = o.members.iter().find(|o| o.local == m.local) {
                        m.become_(o);
                    }
                }
            }
        }
        self.renew();
    }

    /// The member of this bus that something called `wanted` on its own sheet is.
    fn member(&self, wanted: &Conn) -> Option<Place> {
        match self.kind {
            Kind::Net => None,
            // Members of a vector match by place, as each sheet may call them otherwise.
            Kind::Vector => {
                let i = self.members.iter().position(|m| m.index == wanted.index)?;
                Some((i, None))
            }
            Kind::Group => {
                let mut found = None;
                for (i, m) in self.members.iter().enumerate() {
                    if m.kind == Kind::Vector {
                        let j = m.members.iter().position(|n| n.local == wanted.local);
                        found = j.map(|j| (i, Some(j))).or(found);
                    } else if m.local == wanted.local {
                        found = Some((i, None));
                        break;
                    }
                }
                found.or_else(|| {
                    let mut flat = self.members.iter().enumerate().flat_map(|(i, m)| match m.kind {
                        Kind::Vector => (0..m.members.len()).map(|j| (i, Some(j))).collect(),
                        _ => vec![(i, None)],
                    });
                    flat.nth(wanted.index?)
                })
            }
        }
    }

    fn at(&self, (i, j): Place) -> Option<&Conn> {
        let m = self.members.get(i)?;
        j.map_or(Some(m), |j| m.members.get(j))
    }

    fn at_mut(&mut self, (i, j): Place) -> Option<&mut Conn> {
        let m = self.members.get_mut(i)?;
        match j {
            None => Some(m),
            Some(j) => m.members.get_mut(j),
        }
    }

    /// What the nets in it are called on its sheet.
    fn local_nets(&self) -> Vec<String> {
        let nets = |m: &Self| {
            if m.is_bus() {
                m.local_nets()
            } else {
                vec![m.whole_local()]
            }
        };
        self.members.iter().flat_map(nets).collect()
    }

    /// Every net in it, through buses inside buses.
    fn nets(&self, out: &mut Vec<String>) {
        for m in &self.members {
            if m.is_bus() {
                m.nets(out)
            } else {
                out.push(m.full.clone())
            }
        }
    }
}

/// A member of a bus, or a member of a member.
type Place = (usize, Option<usize>);

/// KiCad's CONNECTION_SUBGRAPH: what is joined on one sheet.
struct Sub {
    sheet: usize,
    items: Vec<Item>,
    drivers: Vec<Driver>,
    /// A place in `drivers`.
    driver: Option<usize>,
    /// Absent once it is part of another.
    conn: Option<Conn>,
    strong: bool,
    several: bool,
    local: bool,
    dirty: bool,
    unconnected: bool,
    absorbed_by: Option<usize>,
    /// Pins of child sheets: the child's place, and the name.
    down: Vec<(usize, String)>,
    /// Names on hierarchical labels.
    up: Vec<String>,
    /// For a bus, what it carries and who that is on this sheet.
    neighbours: Vec<(Rc<Conn>, Vec<usize>)>,
    /// The other way around.
    buses: Vec<(Rc<Conn>, Vec<usize>)>,
}

impl Sub {
    fn new(sheet: usize) -> Self {
        Self {
            sheet,
            items: vec![],
            drivers: vec![],
            driver: None,
            conn: None,
            strong: false,
            several: false,
            local: false,
            dirty: true,
            unconnected: false,
            absorbed_by: None,
            down: vec![],
            up: vec![],
            neighbours: vec![],
            buses: vec![],
        }
    }

    fn conn(&self) -> &Conn {
        self.conn.as_ref().expect("only asked of what is not part of another")
    }

    fn rank(&self) -> Rank {
        self.driver.map_or(Rank::None, |d| self.drivers[d].rank)
    }

    /// Chooses who names it.
    fn resolve(&mut self, path: &Rc<str>, aliases: &Aliases) {
        let before = self.driver.map(|d| self.drivers[d].item);
        let best = self.drivers.iter().map(|d| d.rank).max();
        let Some(best) = best else { return };
        self.several = self.several || self.drivers.iter().filter(|d| d.rank >= Rank::Hierarchical).count() > 1;
        if best >= Rank::Hierarchical {
            self.strong = true;
            self.drivers.retain(|d| d.rank >= Rank::Hierarchical);
        }
        self.local = best < Rank::GlobalPower;
        let better = |a: &Driver, b: &Driver| {
            let wider = match (&a.carries, &b.carries) {
                (Some(a), Some(b)) => b.is_subset(a).cmp(&a.is_subset(b)).reverse(),
                _ => std::cmp::Ordering::Equal,
            };
            let made = |d: &Driver| d.name.contains("-Pad");
            wider
                .then(b.first.cmp(&a.first))
                .then(made(a).cmp(&made(b)))
                .then_with(|| a.name.cmp(&b.name))
        };
        let all = self.drivers.iter().enumerate().filter(|(_, d)| d.rank == best);
        let Some((chosen, driver)) = all.min_by(|a, b| better(a.1, b.1)) else {
            return;
        };
        let mut conn = Conn::new(
            self.sheet,
            path,
            matches!(
                driver.rank,
                Rank::Local | Rank::LocalPower | Rank::Hierarchical | Rank::SheetPin
            ),
        );
        if before == Some(driver.item)
            && let Some(old) = &self.conn
        {
            conn.suffix = old.suffix.clone();
        }
        conn.set(&driver.name, aliases, 0);
        let carries = conn
            .is_bus()
            .then(|| conn.members.iter().map(Conn::whole_local).collect());
        self.drivers[chosen].carries = carries;
        self.driver = Some(chosen);
        self.conn = Some(conn);
    }
}

struct Graph<'a> {
    schematic: &'a Schematic,
    aliases: Aliases<'a>,
    paths: Vec<Rc<str>>,
    /// By sheet use and the uuid of a child sheet.
    below: HashMap<(usize, &'a str), usize>,
    subs: Vec<Sub>,
    /// Those with a name, and the names they started with.
    by_name: HashMap<String, Vec<usize>>,
    by_sheet: Vec<Vec<usize>>,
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

type Boxed = GeomWithData<Rectangle<[f64; 2]>, usize>;

/// Half the usual width of a bus, which is how near counts as touching it.
const BUS_REACH: Nm = 152_400;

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

fn runs_by(w: &Wire, p: Point, by: Nm) -> bool {
    touches(w.start, w.end, p, by)
}

/// What a bus such as `USB{DP DM}` carries, as it is called on its sheet. `None` for anything else,
/// buses that are only numbered among it.
pub fn bus_group(schematic: &Schematic, label: &str) -> Option<Vec<String>> {
    let mut conn = Conn::new(0, &"/".into(), true);
    conn.set(&escape(label), &aliases(schematic), 0);
    (conn.kind == Kind::Group).then(|| conn.local_nets())
}

fn aliases(schematic: &Schematic) -> Aliases<'_> {
    let all = schematic.sheets.iter().flat_map(|s| s.bus_aliases.iter());
    all.map(|a| (&*a.name, &a.members[..])).collect()
}

impl<'a> Graph<'a> {
    fn new(schematic: &'a Schematic) -> Self {
        let paths = (0..schematic.instances.len())
            .map(|i| Page::new(schematic, i).map_or_else(|| "/".into(), |p| p.path().into()));
        let mut below = HashMap::new();
        for (i, at) in schematic.instances.iter().enumerate() {
            if let Some(p) = at.parent {
                below.insert((p, at.path.rsplit('/').next().unwrap_or("")), i);
            }
        }
        Self {
            schematic,
            aliases: aliases(schematic),
            paths: paths.collect(),
            below,
            subs: vec![],
            by_name: HashMap::new(),
            by_sheet: vec![],
        }
    }

    /// Finds what touches on one use of a sheet. What has no name goes to `loose`.
    fn read(&mut self, page: Page<'a>, loose: &mut Vec<Found>) {
        let (instance, sheet) = (page.instance, page.sheet());
        let mut items: Vec<(Item, End)> = vec![];
        let mut at: BTreeMap<(Nm, Nm), Vec<usize>> = BTreeMap::new();
        let mut add = |item, end, points: &[Point]| {
            for p in points {
                at.entry((p.x, p.y)).or_default().push(items.len());
            }
            items.push((item, end));
        };
        for (i, w) in sheet.wires.iter().enumerate() {
            let end = if w.kind == WireKind::Bus { End::Bus } else { End::Wire };
            add(Item::Wire(i as u32), end, &[w.start, w.end]);
        }
        for (i, j) in sheet.junctions.iter().enumerate() {
            add(Item::Junction(i as u32), End::Other, &[j.at]);
        }
        for (i, &p) in sheet.no_connects.iter().enumerate() {
            add(Item::NoConnect(i as u32), End::Other, &[p]);
        }
        for (i, &(a, b)) in sheet.bus_entries.iter().enumerate() {
            add(Item::BusEntry(i as u32), End::Entry, &[a, b]);
        }
        for (i, s) in sheet.symbols.iter().enumerate() {
            for (n, p) in pins(sheet, s, page.unit(s)).enumerate() {
                let end = if p.kind == PinKind::NoConnect {
                    End::Never
                } else {
                    End::Other
                };
                add(Item::Pin(i as u32, n as u32), end, &[s.apply(p.at)]);
            }
        }
        for (i, l) in sheet.labels.iter().enumerate() {
            let bus = l.kind == LabelKind::Local && bus::parse(&l.text).is_some();
            add(
                Item::Label(i as u32),
                if bus { End::BusLabel } else { End::Other },
                &[l.at],
            );
        }
        for (i, c) in sheet.children.iter().enumerate() {
            for (n, p) in c.pins.iter().enumerate() {
                add(Item::SheetPin(i as u32, n as u32), End::Other, &[p.at]);
            }
        }

        let lines = RTree::bulk_load(
            sheet
                .wires
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let by = if w.kind == WireKind::Bus {
                        BUS_REACH.max(w.width / 2) + 100
                    } else {
                        100
                    };
                    let r = Rect::around([w.start, w.end]).grown(by);
                    Boxed::new(
                        Rectangle::from_corners([r.min.x as f64, r.min.y as f64], [r.max.x as f64, r.max.y as f64]),
                        i,
                    )
                })
                .collect(),
        );
        let near = |p: Point| {
            let mut found: Vec<usize> = lines
                .locate_in_envelope_intersecting(AABB::from_point([p.x as f64, p.y as f64]))
                .map(|b| b.data)
                .collect();
            found.sort_unstable();
            found
        };
        let first_pin = |symbol| items.iter().position(|x| x.0 == Item::Pin(symbol, 0));
        let mut edges = jumpers::joined(page, first_pin);
        // Wires come first, so their place among the wires is their place among the items.
        for (i, l) in sheet.labels.iter().enumerate() {
            let on: Vec<usize> = near(l.at)
                .into_iter()
                .filter(|&w| runs_by(&sheet.wires[w], l.at, 100))
                .collect();
            if on.len() > 1 {
                at.entry((l.at.x, l.at.y)).or_default().extend(&on);
            }
            let bus = on.iter().find(|&&w| sheet.wires[w].kind == WireKind::Bus);
            if let Some(&w) = bus.or(on.first()) {
                let label = items.iter().position(|x| x.0 == Item::Label(0)).unwrap_or(0) + i;
                edges.push((label, w));
            }
        }
        for j in sheet.junctions.iter() {
            let through = near(j.at).into_iter().filter(|&w| {
                let w = &sheet.wires[w];
                runs_by(w, j.at, 1) && w.start != j.at && w.end != j.at
            });
            at.entry((j.at.x, j.at.y)).or_default().extend(through);
        }
        for (&(x, y), here) in &at {
            let p = Point::new(x, y);
            let on_bus = near(p).into_iter().any(|w| {
                let w = &sheet.wires[w];
                w.kind == WireKind::Bus && runs_by(w, p, BUS_REACH.max(w.width / 2) + 100)
            });
            for (n, &a) in here.iter().enumerate() {
                edges.extend(
                    here[n + 1..]
                        .iter()
                        .filter(|&&b| joins(items[a].1, items[b].1, on_bus))
                        .map(|&b| (a, b)),
                );
            }
        }

        // Union, always to the lower number, so a group stands where its first item does.
        let mut root: Vec<usize> = (0..items.len()).collect();
        fn find(root: &mut [usize], mut i: usize) -> usize {
            while root[i] != i {
                root[i] = root[root[i]];
                i = root[i];
            }
            i
        }
        for (a, b) in edges {
            let (a, b) = (find(&mut root, a), find(&mut root, b));
            root[a.max(b)] = a.min(b);
        }
        let mut groups: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
        for (i, item) in items.iter().enumerate() {
            groups.entry(find(&mut root, i)).or_default().push(item.0);
        }
        for items in groups.into_values() {
            let sub = self.sub(page, items);
            if sub.driver.is_some() {
                self.subs.push(sub);
            } else {
                let bus = |i: &Item| matches!(i, Item::Wire(w) if sheet.wires[*w as usize].kind == WireKind::Bus);
                loose.push(Found {
                    group: Group {
                        instance: instance as u32,
                        net: Net(0),
                        bus: sub.items.iter().any(bus),
                        items: sub.items,
                        driver: None,
                        names: vec![],
                        local: String::new(),
                        members: vec![],
                        buses: vec![],
                    },
                    name: String::new(),
                    members: vec![],
                });
            }
        }
    }

    fn sub(&self, page: Page<'a>, items: Vec<Item>) -> Sub {
        let sheet = page.sheet();
        let mut s = Sub::new(page.instance);
        s.unconnected = items.iter().any(|&i| match i {
            Item::NoConnect(_) => true,
            Item::Pin(i, n) => pin(page, i, n).is_some_and(|(_, p)| p.kind == PinKind::NoConnect),
            _ => false,
        });
        for &item in &items {
            let driver = |rank, name| Driver {
                item,
                rank,
                name,
                alone: None,
                first: false,
                carries: None,
            };
            match item {
                Item::Label(i) => {
                    let l = &sheet.labels[i as usize];
                    let rank = match l.kind {
                        LabelKind::Local => Rank::Local,
                        LabelKind::Global(_) => Rank::Global,
                        LabelKind::Hierarchical(_) => Rank::Hierarchical,
                        LabelKind::Directive => continue,
                    };
                    let name = escape(&page.shown(Owner::Label(i as usize), &l.text));
                    if rank == Rank::Hierarchical {
                        s.up.push(name.clone());
                    }
                    s.drivers.push(driver(rank, name));
                }
                Item::SheetPin(i, n) => {
                    let child = &sheet.children[i as usize];
                    let p = &child.pins[n as usize];
                    let name = escape(&page.shown(Owner::Child(i as usize), &p.text));
                    if let Some(&below) = self.below.get(&(page.instance, &*child.uuid)) {
                        s.down.push((below, name.clone()));
                    }
                    let output = matches!(p.kind, LabelKind::Hierarchical(PortShape::Output));
                    s.drivers.push(Driver {
                        first: output,
                        ..driver(Rank::SheetPin, name)
                    });
                }
                Item::Pin(i, n) => {
                    let Some((symbol, p)) = pin(page, i, n) else { continue };
                    let def = symbol.def.map(|d| &sheet.library[d]);
                    let power = def.is_some_and(|d| d.power);
                    let local = def.is_some_and(|d| d.local);
                    if p.kind == PinKind::PowerIn && (power || !p.visible) {
                        let value = property(&symbol.properties, "Value").unwrap_or("");
                        let name = if power {
                            escape(&page.shown(Owner::Symbol(i as usize), value))
                        } else {
                            escape(&unescape(&library_pin(page, symbol, p).name))
                        };
                        // Pins of power symbols go before hidden pins of parts.
                        s.drivers.push(Driver {
                            first: power,
                            ..driver(if local { Rank::LocalPower } else { Rank::GlobalPower }, name)
                        });
                        continue;
                    }
                    let virtual_ = |all| property(all, "Reference").is_some_and(|r| r.starts_with('#'));
                    let rank = if !symbol.on_board || def.is_some_and(|d| virtual_(&d.properties)) {
                        Rank::None
                    } else if virtual_(&symbol.properties) {
                        continue;
                    } else {
                        Rank::Pin
                    };
                    let name = |alone| pin_name(page, symbol, p, alone);
                    s.drivers.push(Driver {
                        alone: Some(name(true)),
                        ..driver(rank, name(s.unconnected))
                    });
                }
                _ => {}
            }
        }
        s.items = items;
        s.resolve(&self.paths[page.instance], &self.aliases);
        s
    }

    fn index_names(&mut self) {
        for (i, s) in self.subs.iter().enumerate() {
            let c = s.conn();
            self.by_name.entry(c.full.clone()).or_default().push(i);
            // Two vectors of one name and different lengths must not meet by accident either.
            if c.kind == Kind::Vector {
                self.by_name.entry(prefix_only(&c.full)).or_default().push(i);
            }
        }
    }

    /// Every net a bus label carries is there on that sheet, wire or no wire.
    fn add_bus_members(&mut self) {
        for i in 0..self.subs.len() {
            let s = &self.subs[i];
            let label = s.driver.is_some_and(|d| matches!(s.drivers[d].item, Item::Label(_)));
            if !label {
                continue;
            }
            let sheet = s.sheet;
            let names: Vec<String> = s
                .conn()
                .members
                .iter()
                .filter(|m| !m.is_bus())
                .map(Conn::whole_local)
                .collect();
            for name in names {
                let mut conn = Conn::new(sheet, &self.paths[sheet], true);
                conn.name = name.clone();
                conn.renew();
                self.by_name.entry(name).or_default().push(self.subs.len());
                self.subs.push(Sub {
                    conn: Some(conn),
                    strong: true,
                    ..Sub::new(sheet)
                });
            }
        }
    }

    /// Joins what has the same name on one sheet, and gives names that would clash a number.
    fn join_names(&mut self) {
        self.by_sheet = vec![vec![]; self.paths.len()];
        for (i, s) in self.subs.iter().enumerate() {
            self.by_sheet[s.sheet].push(i);
        }
        let mut changed = vec![];
        for i in 0..self.subs.len() {
            if self.subs[i].absorbed_by.is_some() {
                continue;
            }
            if !self.subs[i].strong {
                self.number(i);
            }
            if self.subs[i].strong && self.gather(i) {
                changed.push(i);
            }
        }
        for i in changed {
            let s = &mut self.subs[i];
            if s.absorbed_by.is_none() {
                s.resolve(&self.paths[s.sheet], &self.aliases);
            }
        }
        for s in &mut self.by_sheet {
            s.retain(|&i| self.subs[i].absorbed_by.is_none());
        }
    }

    /// Gives what only a pin names a name of its own.
    fn number(&mut self, i: usize) {
        let s = &mut self.subs[i];
        let label = s.driver.map_or("", |d| &s.drivers[d].name).to_owned();
        let Some(conn) = &mut s.conn else { return };
        let count = |k: &str| self.by_name.get(k).map_or(0, Vec::len);
        let mut key = conn.full.clone();
        if count(&key) <= 1 && conn.kind == Kind::Vector {
            key = prefix_only(&key);
        }
        if count(&key) > 1 {
            for n in 1.. {
                if conn.kind == Kind::Group {
                    // The number goes before the brace, and a bus without a name gets one, so that
                    // two of them do not meet.
                    let brace = label
                        .find('{')
                        .filter(|_| conn.bus_prefix.is_empty())
                        .unwrap_or(conn.bus_prefix.len());
                    let prefix = if brace == 0 {
                        "BUS"
                    } else {
                        label.get(..brace).unwrap_or("BUS")
                    };
                    let label = format!("{prefix}_{n}{}", label.get(brace..).unwrap_or(""));
                    conn.set(&label, &self.aliases, 0);
                } else {
                    conn.suffix = format!("_{n}");
                    conn.renew();
                }
                if !self.by_name.contains_key(&conn.full) {
                    break;
                }
            }
            if let Some(all) = self.by_name.get_mut(&key) {
                all.retain(|&s| s != i);
            }
            self.by_name.insert(conn.full.clone(), vec![i]);
        }
        // A sheet pin can meet other names on its sheet, unless something there already has its
        // name without a path.
        let s = &self.subs[i];
        let pin = s.driver.is_some_and(|d| s.drivers[d].rank == Rank::SheetPin);
        let taken = self.by_name.get(&s.conn().short);
        if pin && !taken.is_some_and(|all| all.iter().any(|&o| self.subs[o].sheet == s.sheet)) {
            self.subs[i].strong = true;
        }
    }

    /// Takes in everything on the sheet with one of its names, and notes what a bus carries.
    fn gather(&mut self, i: usize) -> bool {
        let sheet = self.subs[i].sheet;
        let others: Vec<usize> = self.by_sheet[sheet]
            .iter()
            .copied()
            .filter(|&o| o != i && self.subs[o].strong && self.subs[o].absorbed_by.is_none())
            .collect();
        let bus = self.subs[i].conn().is_bus();
        let kind = self.subs[i].conn().kind;
        let mut check = vec![Rc::new(self.subs[i].conn().clone())];
        check.extend(self.other_names(i));
        let mut took = false;
        let mut n = 0;
        while let Some(member) = check.get(n).cloned() {
            n += 1;
            check.extend(member.members.iter().cloned().map(Rc::new));
            for &o in &others {
                let other = &self.subs[o];
                let Some(conn) = &other.conn else { continue };
                let secondary = || {
                    let rest = other
                        .drivers
                        .iter()
                        .enumerate()
                        .filter(|(d, _)| Some(*d) != other.driver);
                    other.several
                        && rest
                            .into_iter()
                            .any(|(_, d)| d.rank != Rank::SheetPin && d.name == member.short)
                };
                if conn.short != member.short && !secondary() {
                    continue;
                }
                if bus && !conn.is_bus() {
                    link(&mut self.subs[i].neighbours, &member, o);
                    link(&mut self.subs[o].buses, &member, i);
                } else if conn.kind == kind {
                    check.extend(self.other_names(o));
                    self.absorb(i, o);
                    took = true;
                }
            }
        }
        took
    }

    /// The names it has besides the chosen one.
    fn other_names(&self, i: usize) -> Vec<Rc<Conn>> {
        let s = &self.subs[i];
        let rest = s.drivers.iter().enumerate().filter(|(d, _)| Some(*d) != s.driver);
        rest.filter_map(|(_, d)| self.default(s.sheet, d))
            .filter(|c| c.kind == s.conn().kind && c.short != s.conn().short)
            .map(Rc::new)
            .collect()
    }

    /// What a label or power pin would be called on its own.
    fn default(&self, sheet: usize, d: &Driver) -> Option<Conn> {
        if d.rank < Rank::Hierarchical {
            return None;
        }
        let mut c = Conn::new(sheet, &self.paths[sheet], true);
        c.set(&d.name, &self.aliases, 0);
        Some(c)
    }

    fn absorb(&mut self, i: usize, o: usize) {
        let other = &mut self.subs[o];
        other.absorbed_by = Some(i);
        other.dirty = false;
        other.conn = None;
        other.driver = None;
        let other = std::mem::replace(
            other,
            Sub {
                absorbed_by: Some(i),
                dirty: false,
                ..Sub::new(other.sheet)
            },
        );
        let s = &mut self.subs[i];
        s.items.extend(other.items);
        s.drivers.extend(other.drivers);
        s.down.extend(other.down);
        s.up.extend(other.up);
        s.neighbours.extend(other.neighbours);
        s.buses.extend(other.buses);
        s.several |= other.several;
    }

    /// What `i` has become part of.
    fn owner(&self, mut i: usize) -> usize {
        while let Some(next) = self.subs[i].absorbed_by {
            i = next;
        }
        i
    }

    fn renamed(&mut self, i: usize, was: &str) {
        let now = self.subs[i].conn().full.clone();
        if now != was {
            if let Some(all) = self.by_name.get_mut(was) {
                all.retain(|&s| s != i);
            }
            self.by_name.entry(now).or_default().push(i);
        }
    }

    /// Carries names across sheets, from global names and through sheet pins.
    fn join_sheets(&mut self) {
        let live: Vec<usize> = (0..self.subs.len())
            .filter(|&i| self.subs[i].absorbed_by.is_none())
            .collect();
        let global: Vec<usize> = live.iter().copied().filter(|&i| !self.subs[i].local).collect();

        // Names that meet anywhere are one net, however many steps apart they are.
        let mut root: HashMap<usize, usize> = global.iter().map(|&i| (i, i)).collect();
        fn find(root: &mut HashMap<usize, usize>, mut i: usize) -> usize {
            while root[&i] != i {
                let up = root[&root[&i]];
                root.insert(i, up);
                i = up;
            }
            i
        }
        let mut called: HashMap<&str, usize> = HashMap::new();
        for &i in &global {
            for d in self.subs[i].drivers.iter().filter(|d| d.rank >= Rank::GlobalPower) {
                let first = *called.entry(&d.name).or_insert(i);
                let (a, b) = (find(&mut root, first), find(&mut root, i));
                if a != b {
                    let key = |i: usize| (std::cmp::Reverse(self.subs[i].rank()), &self.subs[i].conn().full);
                    let (win, lose) = if key(a) < key(b) { (a, b) } else { (b, a) };
                    root.insert(lose, win);
                }
            }
        }
        for &i in &global {
            let r = find(&mut root, i);
            if self.subs[i].conn().full != self.subs[r].conn().full {
                self.rename(i, &self.subs[r].conn().clone());
            }
        }

        for &i in &live {
            if !self.subs[i].dirty {
                continue;
            }
            if !self.subs[i].local && self.subs[i].several {
                for d in 0..self.subs[i].drivers.len() {
                    let s = &self.subs[i];
                    let (name, everywhere) = (&s.drivers[d].name, s.drivers[d].rank >= Rank::GlobalPower);
                    if s.driver == Some(d) || *name == s.conn().full {
                        continue;
                    }
                    let same: Vec<usize> = global
                        .iter()
                        .copied()
                        .filter(|&o| o != i && (everywhere || self.subs[o].sheet == s.sheet))
                        .filter(|&o| self.subs[o].drivers.iter().any(|d| d.name == *name))
                        .collect();
                    for o in same {
                        self.rename(o, &self.subs[i].conn().clone());
                        self.subs[o].dirty = false;
                        self.propagate(o, false);
                    }
                }
            }
            self.propagate(i, false);
        }
        for &i in &live {
            if self.subs[i].dirty {
                self.propagate(i, true);
            }
        }
    }

    fn rename(&mut self, i: usize, to: &Conn) {
        let Some(conn) = &mut self.subs[i].conn else { return };
        let was = conn.full.clone();
        conn.become_(to);
        self.renamed(i, &was);
    }

    /// Finds everything one name reaches up and down the sheets, and settles on the best.
    fn propagate(&mut self, i: usize, force: bool) {
        let mut stale = vec![];
        if self.subs[i].conn().is_bus() {
            self.tell_members(i, force, &mut stale);
        }
        let s = &self.subs[i];
        if s.up.is_empty() && s.down.is_empty() {
            self.subs[i].dirty = false;
            return;
        }
        // Seen from above or below soon enough.
        if !force && !s.up.is_empty() && !s.down.is_empty() {
            return;
        }
        let mut seen = HashSet::from([i]);
        let mut found = vec![i];
        let mut n = 0;
        while let Some(&at) = found.get(n) {
            n += 1;
            let s = &self.subs[at];
            for (below, name) in &s.down {
                for &c in &self.by_sheet[*below] {
                    let other = &self.subs[c];
                    if other.strong && other.up.contains(name) && seen.insert(c) {
                        found.push(c);
                    }
                }
            }
            let parent = self.schematic.instances[s.sheet].parent.filter(|_| !s.up.is_empty());
            for &c in parent.map_or(&[][..], |p| &self.by_sheet[p]) {
                let other = &self.subs[c];
                let pin = other
                    .down
                    .iter()
                    .any(|(below, name)| *below == s.sheet && s.up.contains(name));
                if pin && other.conn().kind == s.conn().kind && seen.insert(c) {
                    found.push(c);
                }
            }
        }
        for &c in &found {
            self.subs[c].dirty = false;
        }

        let depth = |i: usize| self.paths[self.subs[i].sheet].matches('/').count();
        let mut best = i;
        if self.subs[i].rank() < Rank::GlobalPower {
            for &c in &found[1..] {
                let (a, b) = (&self.subs[c], &self.subs[best]);
                let (rank, highest) = (a.rank(), b.rank());
                let (strong, was) = (rank >= Rank::Hierarchical, highest >= Rank::Hierarchical);
                let better = rank >= Rank::GlobalPower
                    || (!was && strong)
                    || (rank > highest && strong)
                    || (rank == highest && strong && depth(c) < depth(best))
                    || (rank == highest && depth(c) <= depth(best) && a.conn().full < b.conn().full);
                if better {
                    best = c;
                }
            }
        }
        let bus = self.subs[best].conn().is_bus();
        for &c in &found {
            if c != best {
                self.rename(c, &self.subs[best].conn().clone());
            }
            if bus {
                self.tell_members(c, force, &mut stale);
            }
        }
        // A wire of the bus may have got a better name on the way, which the other sheets need too.
        if bus {
            for (sub, place) in std::mem::take(&mut stale) {
                let Some(member) = self.subs[sub].conn().at(place).cloned() else {
                    continue;
                };
                for &c in &found {
                    let conn = self.subs[c].conn.as_mut();
                    if let Some(m) = conn.and_then(|c| c.member(&member).and_then(|p| c.at_mut(p))) {
                        m.become_(&member);
                        self.tell_members(c, force, &mut stale);
                    }
                }
            }
        }
    }

    /// Brings what a bus carries and the wires of those names on its sheet to one name.
    fn tell_members(&mut self, bus: usize, force: bool, stale: &mut Vec<(usize, Place)>) {
        let mut all = self.subs[bus].neighbours.clone();
        // The first of several names on one wire wins, so their order must not be chance.
        all.sort_by(|a, b| a.0.full.cmp(&b.0.full));
        for (key, subs) in all {
            for &n in &subs {
                let n = self.owner(n);
                let conn = self.subs[bus].conn();
                let place = conn.member(&key).or_else(|| {
                    // It may go by another of its names in the bus above.
                    let s = &self.subs[n];
                    let mut names = s.drivers.iter().filter(|_| s.several);
                    names.find_map(|d| conn.member(&self.default(s.sheet, d)?))
                });
                let Some((place, member)) = place.and_then(|p| Some((p, conn.at(p)?.clone()))) else {
                    continue;
                };
                let s = &self.subs[n];
                let name = s.conn();
                if name.full == member.full || name.is_bus() {
                    continue;
                }
                // Named from another sheet already.
                if name.sheet != s.sheet
                    && (name.sheet != conn.sheet || conn.members.iter().any(|m| m.full == name.full))
                {
                    continue;
                }
                if s.rank() < Rank::GlobalPower {
                    self.rename(n, &member);
                    self.subs[n].dirty = true;
                    self.propagate(n, force);
                }
                let name = self.subs[n].conn().clone();
                if name.full != member.full
                    && let Some(m) = self.subs[bus].conn.as_mut().and_then(|c| c.at_mut(place))
                {
                    m.become_(&name);
                    if !stale.contains(&(bus, place)) {
                        stale.push((bus, place));
                    }
                }
            }
        }
    }

    /// A wire on two buses ties the names in both.
    fn join_buses(&mut self) {
        for i in 0..self.subs.len() {
            if self.subs[i].absorbed_by.is_some() || self.subs[i].buses.len() < 2 || self.subs[i].conn().is_bus() {
                continue;
            }
            let conn = self.subs[i].conn().clone();
            for (key, parents) in self.subs[i].buses.clone() {
                for p in parents {
                    let p = self.owner(p);
                    // A bus is there once for every sheet it is on.
                    let name = self.subs[p].conn().full.clone();
                    let mut same = vec![p];
                    for &o in self.by_name.get(&name).into_iter().flatten() {
                        let o = self.owner(o);
                        let c = self.subs[o].conn();
                        if c.is_bus() && c.full == name && !same.contains(&o) {
                            same.push(o);
                        }
                    }
                    for b in same {
                        let bus = self.subs[b].conn();
                        let Some(place) = bus.member(&key) else { continue };
                        let Some(old) = bus.at(place).map(|m| m.full.clone()).filter(|n| *n != conn.full) else {
                            continue;
                        };
                        let mut far: Vec<usize> = vec![];
                        for (k, subs) in &self.subs[b].neighbours {
                            if bus.member(k) == Some(place) {
                                far.extend(subs.iter().filter(|&&n| self.subs[n].rank() < Rank::GlobalPower));
                            }
                        }
                        far.extend(self.by_name.get(&old).into_iter().flatten());
                        if let Some(m) = self.subs[b].conn.as_mut().and_then(|c| c.at_mut(place)) {
                            m.become_(&conn);
                        }
                        for f in far {
                            self.rename(self.owner(f), &conn);
                        }
                    }
                }
            }
        }
    }

    fn finish(mut self, loose: Vec<Found>) -> Vec<Found> {
        for s in &mut self.subs {
            // A pin all by itself is not connected, whatever else it is called.
            if !s.strong
                && let [Driver { alone: Some(name), .. }] = &s.drivers[..]
                && let Some(conn) = &mut s.conn
            {
                conn.set(name, &self.aliases, 0);
            }
        }
        let stays = |s: &Sub| !s.items.is_empty() && s.conn.is_some();
        let mut places = vec![None; self.subs.len()];
        for (n, i) in (0..self.subs.len()).filter(|&i| stays(&self.subs[i])).enumerate() {
            places[i] = Some(n as u32);
        }
        let mut found = vec![];
        for s in self.subs.iter().filter(|s| stays(s)) {
            let conn = s.conn();
            let mut members = vec![];
            conn.nets(&mut members);
            let buses = s.buses.iter().flat_map(|b| &b.1);
            let mut buses: Vec<u32> = buses.filter_map(|&b| places[self.owner(b)]).collect();
            buses.sort_unstable();
            buses.dedup();
            found.push(Found {
                group: Group {
                    instance: s.sheet as u32,
                    net: Net(0),
                    items: s.items.clone(),
                    driver: s.driver.map(|d| s.drivers[d].item),
                    names: s.drivers.iter().map(|d| (d.item, d.name.clone())).collect(),
                    local: conn.whole_local(),
                    members: conn.local_nets(),
                    bus: conn.is_bus(),
                    buses,
                },
                name: conn.full.clone(),
                members,
            });
        }
        found.extend(loose);
        found
    }
}

fn link(all: &mut Vec<(Rc<Conn>, Vec<usize>)>, member: &Rc<Conn>, sub: usize) {
    match all.iter_mut().find(|(m, _)| Rc::ptr_eq(m, member)) {
        Some((_, subs)) if subs.contains(&sub) => {}
        Some((_, subs)) => subs.push(sub),
        None => all.push((member.clone(), vec![sub])),
    }
}

fn prefix_only(name: &str) -> String {
    format!("{}[]", name.split('[').next().unwrap_or(""))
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

fn pin<'a>(page: Page<'a>, symbol: u32, n: u32) -> Option<(&'a Symbol, &'a PinDef)> {
    let s = page.sheet().symbols.get(symbol as usize)?;
    Some((s, pins(page.sheet(), s, page.unit(s)).nth(n as usize)?))
}

/// The pin before another function was chosen for it, which is what names nets.
fn library_pin<'a>(page: Page<'a>, symbol: &'a Symbol, p: &'a PinDef) -> &'a PinDef {
    let library = &page.sheet().library;
    let plain = symbol.def.and_then(|d| library.get(library.get(d)?.plain?));
    let mut pins = plain.into_iter().flat_map(|d| d.units.iter().flat_map(|u| &u.pins));
    pins.find(|o| o.number == p.number).unwrap_or(p)
}

/// What a net is called when only a pin names it.
fn pin_name(page: Page, symbol: &Symbol, p: &PinDef, alone: bool) -> String {
    let alone = alone || p.kind == PinKind::NoConnect;
    let start = if alone { "unconnected-(" } else { "Net-(" };
    let known = library_pin(page, symbol, p);
    let name = unescape(&known.name);
    let pad = stacked(&p.number).map_or_else(|| p.number.to_string(), |all| all[0].clone());
    let reference = page.reference(symbol);
    if reference.ends_with('?') {
        // KiCad adds a hash of the uuid here. Anything that tells symbols apart does.
        let id = symbol.uuid.split('-').next().unwrap_or("");
        return format!("{start}{reference}-{id}-Pad{pad})");
    }
    let pad = escape(&pad);
    if name.is_empty() || *name == *p.number {
        return format!("{start}{reference}-Pad{pad})");
    }
    let twin = |o: &PinDef| o.name == p.name && o.number != p.number && alone == (o.kind == PinKind::NoConnect);
    let several = pins(page.sheet(), symbol, page.unit(symbol)).any(twin);
    let whole = page.full_reference(symbol);
    let name = escape(&name);
    if alone || several {
        format!("{start}{whole}-{name}-Pad{pad})")
    } else {
        format!("{start}{whole}-{name})")
    }
}

//! Steady current through the real copper of some nets, their holes, and the parts between them.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerId, NetId, Pad, PadKind, PadShape, Point};
use rayon::prelude::*;

use crate::control::Control;
use crate::copper::{self, Outlines};
use crate::equations::{self, Csr, Entry, Multigrid};
use crate::map::Map;
use crate::mesh::{
    CAUTION, Cell, Hint, Key, Sheet, Sizes, Xy, corner_weights, quadrature_or_full, slope, stiffness, worst_squares,
};
use crate::setup::{Demand, Pins, Setup};
use crate::stack::{Stack, odd_holes, unfilled};
use crate::{Failure, Problem};

/// Resistance below which a connection counts as perfect: one microvolt at ten amps.
const NOTHING: f64 = 1e-7;
/// The drop left in tying a ring of copper to its hole, in squares. Far below any real error.
const RING: f64 = 1e-4;
/// Error left in the energy by the equation solver, far below that of the mesh.
const GOAL: f64 = 1e-6;
/// Squares are never smaller than this, in nanometres.
const FINEST: f64 = 8000.0;

pub(crate) const SIZES: Sizes = Sizes {
    largest: 2e6,
    smallest: 1e5,
};

/// Where current enters or leaves: some pads, or a bare spot of copper for a measurement.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Pins(Pins),
    /// A round probe pressed on the copper.
    Probe {
        net: String,
        layer: String,
        at: Point,
        diameter: i64,
    },
}

/// One net's copper on one layer, and where its values start in the whole set.
pub(crate) struct Sheeted {
    pub net: NetId,
    /// A place in [`Stack::copper`].
    pub layer: usize,
    pub sheet: Arc<Sheet>,
    pub first: usize,
}

/// A plated hole that joins layers.
pub(crate) struct Hole {
    pub net: NetId,
    pub at: Point,
    /// The two ends of the middle line of a slot, relative to `at`. Both zero for a round hole.
    pub slot: Point,
    pub drill: f64,
    /// Copper around it that belongs to its own pad.
    pub ring: f64,
    pub layers: std::ops::Range<usize>,
    pub via: bool,
    /// Layers it touches, and its value there.
    pub nodes: Vec<(usize, usize)>,
}

impl Hole {
    pub(crate) fn middle(&self) -> Xy {
        [self.at.x as f64, self.at.y as f64]
    }

    /// The cross-section of its plating in square metres. The drill is the finished hole, as in
    /// KiCad, so the plating sits outside it.
    pub(crate) fn section(&self, plating: f64) -> f64 {
        let around = PI * (self.drill * 1e-9 + plating) + 4.0 * self.slot.distance(Point::ZERO) * 1e-9;
        around * plating
    }

    /// Where the copper of a layer is tied to it, and how far out that is.
    fn circle(&self) -> f64 {
        let r = self.drill / 2.0;
        // Tying further out than the wall needs far fewer squares. The ring between is all copper,
        // so its resistance is known exactly.
        if self.ring > r * 1.2 {
            r + 0.7 * (self.ring - r)
        } else {
            r * 1.02
        }
    }

    fn points(&self, radius: f64, n: usize) -> Vec<(Xy, f64)> {
        let length = 2.0 * self.slot.distance(Point::ZERO);
        let around = TAU * radius;
        let n = (n as f64 * (1.0 + 2.0 * length / around)).ceil() as usize;
        let dir = (self.slot.y as f64).atan2(self.slot.x as f64);
        let one = |i: usize| {
            let mut s = (i as f64 + 0.5) / n as f64 * (around + 2.0 * length);
            let (sign, half) = if s < around / 2.0 + length {
                (1.0, 0.0)
            } else {
                (-1.0, PI)
            };
            if sign < 0.0 {
                s -= around / 2.0 + length;
            }
            // Around one end, then along one side.
            let (a, back) = if s < around / 2.0 {
                (s / radius, 0.0)
            } else {
                (PI, s - around / 2.0)
            };
            let turn = dir - PI / 2.0 + half + a;
            let along = sign * (length / 2.0 - back);
            [
                self.at.x as f64 + radius * turn.cos() + along * dir.cos(),
                self.at.y as f64 + radius * turn.sin() + along * dir.sin(),
            ]
        };
        (0..n).map(|i| (one(i), 1.0 / n as f64)).collect()
    }
}

pub(crate) fn holes(board: &Board, stack: &Stack, wanted: impl Fn(NetId) -> bool) -> Vec<Hole> {
    let mut out = Vec::new();
    for v in board.vias.iter().filter(|v| wanted(v.net) && v.drill > 0) {
        out.push(Hole {
            net: v.net,
            at: v.at,
            slot: Point::ZERO,
            drill: v.drill as f64,
            ring: v.size as f64 / 2.0,
            layers: stack.span(v.span.0, v.span.1),
            via: true,
            nodes: vec![],
        });
    }
    for fp in board.footprints.iter() {
        for p in fp.pads.iter().filter(|p| p.kind == PadKind::Through && wanted(p.net)) {
            if let Some(h) = pad_hole(fp, p, stack) {
                out.push(h);
            }
        }
    }
    out
}

fn pad_hole(fp: &Footprint, p: &Pad, stack: &Stack) -> Option<Hole> {
    let (w, h) = p.drill?;
    let short = w.min(h);
    if short <= 0 {
        return None;
    }
    let offset = p.offset.distance(Point::ZERO);
    let ring = match p.shape {
        PadShape::Custom { .. } => 0.0,
        _ => p.size.0.min(p.size.1) as f64 / 2.0 - offset,
    };
    Some(Hole {
        net: p.net,
        at: copper::pad_centre(fp, p),
        slot: Point::new((w - short) / 2, (h - short) / 2).rotated(p.angle),
        drill: short as f64,
        ring: if w == h { ring } else { 0.0 },
        layers: 0..stack.copper.len(),
        via: false,
        nodes: vec![],
    })
}

/// A pad, or a probe, with a value of its own.
#[derive(Clone, Debug)]
pub(crate) struct Contact {
    pub at: Point,
    pub node: usize,
    outlines: Outlines,
    layers: Vec<usize>,
    /// The plated hole it is soldered into.
    hole: Option<usize>,
    net: NetId,
}

/// The two sides of a source, load or measurement.
#[derive(Clone, Debug)]
pub(crate) struct Ends {
    pub from: Vec<usize>,
    pub to: Vec<usize>,
    /// Where the pins join inside the part. `None` when each pin is held to the same current.
    pub joined: Option<(usize, Option<usize>)>,
}

/// Ties around one place: copper around a hole, a pad and its joint, or a pin inside a part.
struct Tie {
    /// A place in [`Stack::copper`], and where on it.
    layer: usize,
    at: Xy,
    /// Whether the entries are for a sheet of 1 S per square, still to be scaled by the copper's own.
    copper: bool,
    entries: Vec<Entry>,
}

/// The mesh, and the network of holes and parts on top. It holds as long as only voltages,
/// currents and temperatures change.
pub(crate) struct Model {
    pub setup: Setup,
    pub stack: Stack,
    pub sheets: Vec<Sheeted>,
    pub holes: Vec<Hole>,
    pub contacts: Vec<Contact>,
    pub sources: Vec<Ends>,
    pub loads: Vec<Ends>,
    pub size: usize,
    ties: Vec<Tie>,
    /// The insides of the sources, and the hold on one point of each circuit.
    inside: Vec<Entry>,
    /// Values with no path to any source.
    dead: Vec<bool>,
}

pub(crate) type CopperCache = HashMap<(NetId, usize), Arc<Outlines>>;

/// Sums small matrices over the same few values before they go to the large one.
#[derive(Default)]
struct Patch {
    entries: HashMap<(u32, u32), f64>,
}

impl Patch {
    /// Adds a tie of strength `g` across a weighted sum of values.
    fn tie(&mut self, sum: &[(u32, f64)], g: f64) {
        for &(i, a) in sum {
            for &(j, b) in sum {
                *self.entries.entry((i, j)).or_default() += g * a * b;
            }
        }
    }

    fn sorted(self) -> Vec<Entry> {
        let mut out: Vec<_> = self.entries.into_iter().map(|((i, j), g)| (i, j, g)).collect();
        out.sort_unstable_by_key(|e| (e.0, e.1));
        out
    }
}

fn resistor(out: &mut Vec<Entry>, a: usize, b: usize, ohms: f64) {
    let (a, b, g) = (a as u32, b as u32, 1.0 / ohms.max(NOTHING));
    out.extend([(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)]);
}

/// The value at a place inside a cell, as a weighted sum of free values.
fn reading(sheet: &Sheet, first: usize, cell: &Cell, local: Xy) -> Vec<(u32, f64)> {
    let mut out: Vec<(u32, f64)> = Vec::with_capacity(8);
    for (&node, w) in cell.nodes.iter().zip(corner_weights(local)) {
        for &(i, share) in sheet.ties(node) {
            let i = i + first as u32;
            match out.iter_mut().find(|e| e.0 == i) {
                Some(e) => e.1 += w * share,
                None => out.push((i, w * share)),
            }
        }
    }
    out
}

fn net_name(board: &Board, net: NetId) -> &str {
    board.nets.get(net.0 as usize).map_or("", |n| &n.name)
}

pub(crate) fn find_part<'a>(board: &'a Board, name: &str) -> Option<&'a Arc<Footprint>> {
    board.footprints.iter().find(|f| f.reference() == name)
}

fn find_net(board: &Board, name: &str) -> Result<NetId, Problem> {
    let found = board.net(name).filter(|&n| n != NetId::NONE);
    found.ok_or_else(|| {
        Problem::new(format!(
            "This board has no net called {name}. Pick another one in the setup."
        ))
    })
}

/// Finds the pads or spot, before any mesh exists.
fn contacts(board: &Board, stack: &Stack, spot: &Spot) -> Result<Vec<Contact>, Vec<Problem>> {
    let one = |p: Problem| vec![p];
    match spot {
        Spot::Probe {
            net,
            layer,
            at,
            diameter,
        } => {
            let net = find_net(board, net).map_err(one)?;
            let layer = stack.copper.iter().position(|c| c.name == *layer).ok_or_else(|| {
                one(Problem::new(format!(
                    "This board has no copper layer called {layer}. Pick another one."
                )))
            })?;
            Ok(vec![Contact {
                at: *at,
                node: 0,
                outlines: vec![copper::circle(*at, (*diameter).max(1) as f64 / 2.0)],
                layers: vec![layer],
                hole: None,
                net,
            }])
        }
        Spot::Pins(pins) => {
            let net = find_net(board, &pins.net).map_err(one)?;
            let part = &pins.part;
            let fp = find_part(board, part).ok_or_else(|| {
                one(Problem::new(format!(
                    "This board has no part called {part}. Pick another one in the setup."
                )))
            })?;
            let mut problems = Vec::new();
            for want in &pins.pads {
                let mut same = fp.pads.iter().filter(|p| *p.number == **want).peekable();
                if same.peek().is_none() {
                    problems.push(Problem::new(format!(
                        "{part} has no pad {want}. Pick another one in the setup."
                    )));
                } else if !same.any(|p| p.net == net) {
                    problems.push(Problem::new(format!(
                        "Pad {want} of {part} is not on {}. Pick another pad or net in the setup.",
                        pins.net
                    )));
                }
            }
            let mut out = Vec::new();
            for p in &fp.pads {
                let wanted = pins.pads.is_empty() || pins.pads.iter().any(|n| **n == *p.number);
                if p.net != net || !wanted || p.kind == PadKind::Unplated {
                    continue;
                }
                let layers: Vec<usize> = (0..stack.copper.len())
                    .filter(|&l| p.layers.contains(stack.copper[l].id))
                    .collect();
                if layers.is_empty() {
                    continue;
                }
                let mut outlines = vec![];
                copper::pad(fp, p, &mut outlines);
                out.push(Contact {
                    at: copper::pad_centre(fp, p),
                    node: 0,
                    outlines: copper::join(&outlines, Default::default()),
                    layers,
                    hole: (p.kind == PadKind::Through).then_some(usize::MAX),
                    net,
                });
            }
            if out.is_empty() && problems.is_empty() {
                problems.push(Problem::new(format!(
                    "{part} has no pad on {}. Pick another part or net in the setup.",
                    pins.net
                )));
            }
            if problems.is_empty() { Ok(out) } else { Err(problems) }
        }
    }
}

fn bounds(rings: &Outlines) -> (Xy, Xy) {
    let r = ecad_model::Rect::around(rings.iter().flatten().copied());
    ([r.min.x as f64, r.min.y as f64], [r.max.x as f64, r.max.y as f64])
}

/// What a solve is for.
pub(crate) enum Job<'a> {
    Setup,
    /// One amp from one spot to another, and nothing else.
    Between(&'a Spot, &'a Spot),
}

impl Model {
    pub(crate) fn new(
        board: &Board,
        setup: &Setup,
        job: &Job,
        cache: &mut CopperCache,
        split: &HashMap<(NetId, usize), HashSet<Key>>,
        sizes: Sizes,
        control: &Control,
    ) -> Result<Self, Failure> {
        let stack = Stack::new(board, setup).map_err(Failure::Problems)?;
        let mut problems: Vec<Problem> = setup.mistakes().into_iter().map(Problem::new).collect();
        let mut all: Vec<Contact> = Vec::new();
        let mut take = |spot: &Spot| match contacts(board, &stack, spot) {
            Ok(found) => {
                let from = all.len();
                all.extend(found);
                (from..all.len()).collect()
            }
            Err(p) => {
                problems.extend(p);
                Vec::new()
            }
        };
        let (mut sources, mut loads) = (vec![], vec![]);
        match job {
            Job::Setup => {
                let mut ends = |from: &Pins, to: &Option<Pins>| Ends {
                    from: take(&Spot::Pins(from.clone())),
                    to: to.as_ref().map_or(vec![], |t| take(&Spot::Pins(t.clone()))),
                    joined: None,
                };
                sources.extend(setup.sources.iter().map(|s| ends(&s.from, &s.to)));
                loads.extend(setup.loads.iter().map(|l| ends(&l.from, &l.to)));
                if setup.sources.is_empty() {
                    problems.push(Problem::new(
                        "There is no source. Say which pins supply the net, then run again.",
                    ));
                }
            }
            Job::Between(a, b) => loads.push(Ends {
                from: take(a),
                to: take(b),
                joined: None,
            }),
        }
        let mut nets: Vec<NetId> = all.iter().map(|c| c.net).collect();
        nets.sort_unstable();
        nets.dedup();
        for &n in &nets {
            problems.extend(unfilled(board, Some(n)));
            problems.extend(odd_holes(board, Some(n)));
        }
        if !problems.is_empty() {
            return Err(Failure::Problems(problems));
        }

        // Copper outlines, once per net and layer.
        control.now("Reading the copper")?;
        let pairs: Vec<(NetId, usize)> = nets
            .iter()
            .flat_map(|&n| (0..stack.copper.len()).map(move |l| (n, l)))
            .collect();
        let missing: Vec<_> = pairs.iter().filter(|p| !cache.contains_key(*p)).copied().collect();
        let made: Vec<_> = missing
            .into_par_iter()
            .map(|(n, l)| ((n, l), Arc::new(copper::on_layer(board, stack.copper[l].id, Some(n)))))
            .collect();
        cache.extend(made);

        control.now("Fitting squares to the copper")?;
        let mut holes = holes(board, &stack, |n| nets.binary_search(&n).is_ok());
        let none = HashSet::new();
        let mut sheets: Vec<Sheeted> = pairs
            .par_iter()
            .map(|&(net, layer)| {
                let mut hints: Vec<Hint> = Vec::new();
                for h in holes.iter().filter(|h| h.net == net && h.layers.contains(&layer)) {
                    let r = h.circle();
                    let far = [r + h.slot.x.abs() as f64, r + h.slot.y.abs() as f64];
                    let at = [h.at.x as f64, h.at.y as f64];
                    hints.push(Hint {
                        min: [at[0] - far[0], at[1] - far[1]],
                        max: [at[0] + far[0], at[1] + far[1]],
                        side: r * sizes.largest / SIZES.largest,
                    });
                }
                for c in all
                    .iter()
                    .filter(|c| c.net == net && c.layers.contains(&layer) && c.hole.is_none())
                {
                    let (min, max) = bounds(&c.outlines);
                    let short = (max[0] - min[0]).min(max[1] - min[1]);
                    let side = (short / 2.0 * sizes.largest / SIZES.largest).max(FINEST);
                    hints.push(Hint { min, max, side });
                }
                let split = split.get(&(net, layer)).unwrap_or(&none);
                Sheeted {
                    net,
                    layer,
                    sheet: Arc::new(Sheet::new(&cache[&(net, layer)], sizes, &hints, split)),
                    first: 0,
                }
            })
            .collect();
        control.check()?;
        sheets.retain(|s| !s.sheet.cells.is_empty());
        let mut size = 0;
        for s in &mut sheets {
            s.first = size;
            size += s.sheet.free;
        }
        let find = |net: NetId, layer: usize| sheets.iter().position(|s| (s.net, s.layer) == (net, layer));

        // Each hole gets a value on every layer whose copper touches it.
        let touching: Vec<Vec<(usize, Vec<Entry>)>> = holes
            .par_iter()
            .map(|h| {
                let on = |layer: usize| {
                    let s = find(h.net, layer)?;
                    Some((s, ring_ties(&sheets[s].sheet, sheets[s].first, h, 1.0)?))
                };
                h.layers.clone().filter_map(on).collect()
            })
            .collect();
        for c in &mut all {
            if c.hole.is_some() {
                c.hole = holes.iter().position(|h| !h.via && h.net == c.net && h.at == c.at);
            }
        }
        let held: HashSet<usize> = all.iter().filter_map(|c| c.hole).collect();
        let place = |p: Point| [p.x as f64, p.y as f64];
        let mut all_ties: Vec<Tie> = Vec::new();
        for (i, (hole, ties)) in holes.iter_mut().zip(touching).enumerate() {
            // A hole that touches one layer changes nothing, unless a pin is soldered into it.
            if ties.len() < 2 && !held.contains(&i) {
                continue;
            }
            for (s, entries) in ties {
                let node = size;
                size += 1;
                hole.nodes.push((sheets[s].layer, node));
                let real = |i: u32| if i == u32::MAX { node as u32 } else { i };
                all_ties.push(Tie {
                    layer: sheets[s].layer,
                    at: place(hole.at),
                    copper: true,
                    entries: entries.into_iter().map(|(a, b, g)| (real(a), real(b), g)).collect(),
                });
            }
        }
        for c in &mut all {
            c.node = size;
            size += 1;
            let mut tie = |layer, entries| {
                all_ties.push(Tie {
                    layer,
                    at: place(c.at),
                    copper: false,
                    entries,
                })
            };
            if let Some(h) = c.hole {
                // The pin and its solder fill the hole, so the pin meets every layer directly.
                for &(layer, n) in &holes[h].nodes {
                    let mut e = Vec::new();
                    resistor(&mut e, c.node, n, NOTHING);
                    tie(layer, e);
                }
                continue;
            }
            for &layer in &c.layers {
                if let Some(s) = find(c.net, layer) {
                    tie(
                        layer,
                        pad_ties(&sheets[s].sheet, sheets[s].first, c, setup.copper.joint),
                    );
                }
            }
        }

        // The parts themselves.
        let mut join = |ends: &mut Ends, ohms: f64| {
            let mut one = |pins: &[usize]| {
                let node = size;
                size += 1;
                for c in pins.iter().map(|&c| &all[c]) {
                    let mut entries = Vec::new();
                    resistor(&mut entries, c.node, node, ohms);
                    all_ties.push(Tie {
                        layer: c.layers[0],
                        at: place(c.at),
                        copper: false,
                        entries,
                    });
                }
                node
            };
            let from = one(&ends.from);
            ends.joined = Some((from, (!ends.to.is_empty()).then(|| one(&ends.to))));
        };
        for (i, ends) in sources.iter_mut().enumerate() {
            join(ends, setup.sources[i].pin_ohms);
        }
        for (i, ends) in loads.iter_mut().enumerate() {
            let ohms = match job {
                Job::Setup => setup.loads[i].pin_ohms,
                // One pin on each side needs nothing to join it.
                Job::Between(..) => (ends.from.len().max(ends.to.len()) > 1).then_some(0.0),
            };
            if let Some(ohms) = ohms {
                join(ends, ohms);
            }
        }
        let mut inside = Vec::new();
        for (s, ends) in setup.sources.iter().zip(&sources) {
            match ends.joined {
                Some((a, Some(b))) => resistor(&mut inside, a, b, s.ohms),
                Some((a, None)) => inside.push((a as u32, a as u32, 1.0 / s.ohms.max(NOTHING))),
                None => {}
            }
        }
        if size > u32::MAX as usize / 32 {
            return Err(Failure::Problems(vec![Problem::new(
                "This is too much copper to solve at this accuracy. Ask for less accuracy.",
            )]));
        }
        let mut model = Self {
            setup: setup.shape(),
            stack,
            sheets,
            holes,
            contacts: all,
            sources,
            loads,
            size,
            ties: all_ties,
            inside,
            dead: vec![],
        };
        model.reach(board, setup)?;
        Ok(model)
    }

    /// Finds what each source reaches, holds one point of every circuit at zero volts, and turns
    /// down loads that nothing feeds.
    fn reach(&mut self, board: &Board, setup: &Setup) -> Result<(), Failure> {
        let mut set: Vec<u32> = (0..self.size as u32).collect();
        fn find(set: &mut [u32], mut i: u32) -> u32 {
            while set[i as usize] != i {
                set[i as usize] = set[set[i as usize] as usize];
                i = set[i as usize];
            }
            i
        }
        let mut join = |a: u32, b: u32| {
            let (a, b) = (find(&mut set, a), find(&mut set, b));
            set[a.max(b) as usize] = a.min(b);
        };
        for s in &self.sheets {
            for c in &s.sheet.cells {
                let mut last = None;
                for &(i, _) in c.nodes.iter().flat_map(|&n| s.sheet.ties(n)) {
                    let i = i + s.first as u32;
                    if let Some(l) = last.replace(i).filter(|&l| l != i) {
                        join(l, i);
                    }
                }
            }
        }
        self.ties
            .iter()
            .flat_map(|t| &t.entries)
            .chain(&self.inside)
            .for_each(|e| join(e.0, e.1));
        for h in &self.holes {
            h.nodes.windows(2).for_each(|w| join(w[0].1 as u32, w[1].1 as u32));
        }
        let mut circuit = |i: usize| find(&mut set, i as u32);

        let mut problems = Vec::new();
        // Which circuits are fed, and whether their return path is part of the picture.
        let mut fed: HashMap<u32, bool> = HashMap::new();
        for (s, ends) in setup.sources.iter().zip(&self.sources) {
            let Some((a, b)) = ends.joined else { continue };
            if s.volts == 0.0 && b.is_some() {
                continue;
            }
            let c = circuit(a);
            if *fed.entry(c).or_insert(b.is_some()) != b.is_some() {
                problems.push(Problem::new(format!(
                    "Source {} shares copper with another source, but only one of them says where its current \
                     returns. Give both a return, or neither.",
                    s.name
                )));
            } else if let Some(b) = b
                && fed.insert(c, true) == Some(true)
                && !self.inside.iter().any(|e| e.2 == HOLD && circuit(e.0 as usize) == c)
            {
                self.inside.push((b as u32, b as u32, HOLD));
            }
        }
        if setup.sources.is_empty() || self.sources.is_empty() {
            // A measurement: the second spot is the reference.
            let (a, b) = (
                self.contacts[self.loads[0].from[0]].node,
                self.contacts[self.loads[0].to[0]].node,
            );
            if circuit(a) != circuit(b) {
                problems.push(Problem::new("No copper joins these two points."));
            }
            fed.insert(circuit(b), true);
            self.inside.push((b as u32, b as u32, HOLD));
        } else {
            for (l, ends) in setup.loads.iter().zip(&self.loads) {
                let mut lost = Vec::new();
                for &c in ends.from.iter().chain(&ends.to) {
                    let contact = &self.contacts[c];
                    if !fed.contains_key(&circuit(contact.node)) {
                        lost.push(contact);
                    }
                }
                if let Some(c) = lost.first() {
                    let what = if lost.len() == ends.from.len() + ends.to.len() {
                        ""
                    } else {
                        "Part of "
                    };
                    problems.push(Problem {
                        text: format!(
                            "{what}{} on {} is not joined to any source by copper. Finish its tracks and areas, or \
                             take it out of the setup.",
                            l.name,
                            net_name(board, c.net)
                        ),
                        at: Some(c.at),
                    });
                    continue;
                }
                let Some(&c) = ends.from.first() else { continue };
                let c = circuit(self.contacts[c].node);
                let returned = ends.to.first().map(|&t| circuit(self.contacts[t].node));
                match (fed.get(&c), returned) {
                    (Some(true), None) => problems.push(Problem::new(format!(
                        "{} does not say where its current returns, but its source does. Pick its ground pins in the \
                         setup.",
                        l.name
                    ))),
                    (Some(false), Some(_)) => problems.push(Problem::new(format!(
                        "{} says where its current returns, but its source does not. Pick the source's ground pins \
                         in the setup.",
                        l.name
                    ))),
                    (_, Some(t)) if t != c => problems.push(Problem::new(format!(
                        "The two sides of {} belong to different circuits. Check its ground pins in the setup.",
                        l.name
                    ))),
                    _ => {}
                }
            }
        }
        if !problems.is_empty() {
            return Err(Failure::Problems(problems));
        }
        self.dead = (0..self.size).map(|i| !fed.contains_key(&circuit(i))).collect();
        Ok(())
    }

    /// Siemens per square of a piece of copper at a temperature.
    fn sheet_siemens(&self, layer: usize, celsius: f64) -> f64 {
        self.stack.copper[layer].thickness / self.setup.copper.resistivity_at(celsius)
    }

    /// Ohms of the plating between two layers of a hole.
    fn barrel(&self, hole: &Hole, a: usize, b: usize, celsius: f64) -> f64 {
        let length = (self.stack.copper[b].depth - self.stack.copper[a].depth).abs();
        self.setup.copper.resistivity_at(celsius) * length / hole.section(self.setup.copper.plating_um * 1e-6)
    }

    fn strength(&self, tie: &Tie, warm: &Warmth) -> f64 {
        if tie.copper {
            self.sheet_siemens(tie.layer, warm.at(tie.layer, tie.at))
        } else {
            1.0
        }
    }

    pub(crate) fn matrix(&self, warm: &Warmth) -> Csr<f64> {
        let blocks: Vec<(usize, Csr<f64>)> = self
            .sheets
            .par_iter()
            .map(|s| {
                let mut e = Vec::with_capacity(s.sheet.cells.len() * 18);
                for c in &s.sheet.cells {
                    let sigma = self.sheet_siemens(s.layer, warm.at(s.layer, s.sheet.middle(c)));
                    let k = stiffness(&c.moments).map(|row| row.map(|v| v * sigma));
                    s.sheet.scatter(&c.nodes, &k, |i, j, v| e.push((i, j, v)));
                }
                (s.first, Csr::from_entries(s.sheet.free, &e))
            })
            .collect();
        let mut loose = self.inside.clone();
        for t in &self.ties {
            let k = self.strength(t, warm);
            loose.extend(t.entries.iter().map(|&(i, j, g)| (i, j, k * g)));
        }
        for h in &self.holes {
            for w in h.nodes.windows(2) {
                let t = warm.at(w[0].0, [h.at.x as f64, h.at.y as f64]);
                resistor(&mut loose, w[0].1, w[1].1, self.barrel(h, w[0].0, w[1].0, t));
            }
        }
        // Copper that nothing feeds would leave the equations without an answer.
        loose.extend(
            self.dead
                .iter()
                .enumerate()
                .filter(|d| *d.1)
                .map(|(i, _)| (i as u32, i as u32, HOLD)),
        );
        Csr::stacked(self.size, &blocks, &loose)
    }

    /// Every net at the voltage its source gives, before any current flows. What is solved for is
    /// the drop from there, or small drops would drown in large voltages.
    pub(crate) fn at_rest(&self, setup: &Setup) -> Vec<f64> {
        let mut level: HashMap<NetId, f64> = HashMap::new();
        for _ in 0..=setup.sources.len() {
            for (s, ends) in setup.sources.iter().zip(&self.sources) {
                let net = |c: Option<&usize>| c.map(|&c| self.contacts[c].net);
                let Some(a) = net(ends.from.first()) else { continue };
                let low = net(ends.to.first()).map(|b| match (level.get(&a), level.get(&b)) {
                    (Some(v), None) if s.volts == 0.0 => (b, *v),
                    (_, v) => (b, v.copied().unwrap_or(0.0)),
                });
                if s.volts == 0.0 && low.is_some_and(|l| !level.contains_key(&a) && l.1 == 0.0) {
                    continue;
                }
                let base = low.map_or(0.0, |l| l.1);
                if let Some((b, v)) = low {
                    level.entry(b).or_insert(v);
                }
                level.entry(a).or_insert(base + s.volts);
            }
        }
        let mut x = vec![0.0; self.size];
        for s in &self.sheets {
            let v = level.get(&s.net).copied().unwrap_or(0.0);
            x[s.first..s.first + s.sheet.free].fill(v);
        }
        for h in &self.holes {
            let v = level.get(&h.net).copied().unwrap_or(0.0);
            h.nodes.iter().for_each(|n| x[n.1] = v);
        }
        for c in &self.contacts {
            x[c.node] = level.get(&c.net).copied().unwrap_or(0.0);
        }
        for ends in self.sources.iter().chain(&self.loads) {
            if let Some((a, b)) = ends.joined {
                x[a] = ends.from.first().map_or(0.0, |&c| x[self.contacts[c].node]);
                if let Some(b) = b {
                    x[b] = ends.to.first().map_or(0.0, |&c| x[self.contacts[c].node]);
                }
            }
        }
        for (i, dead) in self.dead.iter().enumerate() {
            if *dead {
                x[i] = 0.0;
            }
        }
        x
    }

    /// Carries an answer over from another mesh of the same nets.
    pub(crate) fn guess_from(&self, old: &Model, values: &[f64], x: &mut [f64]) {
        for s in &self.sheets {
            let Some(o) = old.sheets.iter().find(|o| (o.net, o.layer) == (s.net, s.layer)) else {
                continue;
            };
            let known = &values[o.first..o.first + o.sheet.free];
            s.sheet.carry(&o.sheet, known, &mut x[s.first..s.first + s.sheet.free]);
        }
        for h in &self.holes {
            for &(layer, node) in &h.nodes {
                let sheet = old.sheets.iter().find(|o| (o.net, o.layer) == (h.net, layer));
                let old_hole = old.holes.iter().find(|o| o.at == h.at && o.net == h.net);
                let same = old_hole.and_then(|o| o.nodes.iter().find(|n| n.0 == layer));
                if let (Some(_), Some(n)) = (sheet, same) {
                    x[node] = values[n.1];
                }
            }
        }
        // Everything after the holes is laid out the same way in both.
        let tail = self.size - self.contacts.first().map_or(self.size, |c| c.node);
        if old.contacts.len() == self.contacts.len() && old.size >= tail {
            let (from, to) = (old.size - tail, self.size - tail);
            x[to..].copy_from_slice(&values[from..]);
        }
    }

    /// Current pushed into every value. `amps` is what each load draws.
    pub(crate) fn drive(&self, setup: &Setup, rest: &[f64], amps: &[f64]) -> Vec<f64> {
        let mut b = vec![0.0; self.size];
        for (s, ends) in setup.sources.iter().zip(&self.sources) {
            // Not zero only where two sources disagree about the same net.
            let i = (s.volts - self.across(ends, rest)) / s.ohms.max(NOTHING);
            if let Some((from, to)) = ends.joined {
                b[from] += i;
                if let Some(to) = to {
                    b[to] -= i;
                }
            }
        }
        for (ends, &amps) in self.loads.iter().zip(amps) {
            match ends.joined {
                Some((from, to)) => {
                    b[from] -= amps;
                    if let Some(to) = to {
                        b[to] += amps;
                    }
                }
                None => {
                    ends.from
                        .iter()
                        .for_each(|&c| b[self.contacts[c].node] -= amps / ends.from.len() as f64);
                    ends.to
                        .iter()
                        .for_each(|&c| b[self.contacts[c].node] += amps / ends.to.len() as f64);
                }
            }
        }
        b
    }

    /// Volts between the two sides of a source or load, at the parts' own ends.
    pub(crate) fn across(&self, ends: &Ends, x: &[f64]) -> f64 {
        match ends.joined {
            Some((a, b)) => x[a] - b.map_or(0.0, |b| x[b]),
            None => {
                let mean = |pins: &[usize]| {
                    pins.iter().map(|&c| x[self.contacts[c].node]).sum::<f64>() / pins.len().max(1) as f64
                };
                mean(&ends.from) - mean(&ends.to)
            }
        }
    }
}

/// Ties one point of a circuit to zero volts. No current flows in it when the circuit is closed.
const HOLD: f64 = 1000.0;

/// Temperature of the copper, in °C.
pub(crate) struct Warmth<'a> {
    /// Used where there is no map.
    pub level: f64,
    pub map: Option<&'a (dyn Fn(usize, Xy) -> f64 + Sync)>,
}

impl Warmth<'_> {
    fn at(&self, layer: usize, p: Xy) -> f64 {
        self.map.map_or(self.level, |m| m(layer, p))
    }
}

/// Ties the copper around a hole to the hole's own value (`u32::MAX`), for 1 S per square. `None`
/// when no copper touches it. `crowd` is how many holes share its square.
pub(crate) fn ring_ties(sheet: &Sheet, first: usize, hole: &Hole, crowd: f64) -> Option<Vec<Entry>> {
    let try_at = |radius: f64, inner: f64| {
        let probe = hole.points(radius, 12);
        let sides = probe
            .iter()
            .filter_map(|(p, _)| sheet.find(*p))
            .map(|i| sheet.square(&sheet.cells[i]).side);
        let least = sides.fold(f64::MAX, f64::min);
        if least == f64::MAX {
            return None;
        }
        let n = ((TAU * radius / least * 2.0).ceil() as usize).clamp(12, 256);
        let points = hole.points(radius, n);
        let found: Vec<_> = points
            .iter()
            .filter_map(|(p, w)| Some((sheet.find(*p)?, *p, *w)))
            .collect();
        // A square larger than the ring cannot show the squeeze around it. What it misses is known:
        // its value stands for a ring at about a quarter of its side (Peaceman, 1978: 0.2 for one
        // hole alone, and 0.27 for an even array).
        let missed = (0.24 * least / crowd.sqrt() / radius).ln().max(0.0);
        // The whole ring conducts like this many squares side by side.
        let total = TAU / ((radius / inner).ln() + missed + RING * TAU);
        let mut patch = Patch::default();
        for (i, p, w) in &found {
            let cell = &sheet.cells[*i];
            let mut sum = reading(sheet, first, cell, sheet.square(cell).local(*p));
            sum.push((u32::MAX, -1.0));
            patch.tie(&sum, total * w);
        }
        Some((found.len() == points.len(), patch))
    };
    let r = hole.drill / 2.0;
    let far = hole.circle();
    if far > r * 1.03
        && let Some((true, patch)) = try_at(far, r)
    {
        return Some(patch.sorted());
    }
    // Hardly a pad of its own on this layer: only copper that reaches the wall counts.
    let near = if far > r { (r + far) / 2.0 } else { f64::MAX }.min(r * 1.02);
    try_at(near, near).map(|(_, patch)| patch.sorted())
}

/// Ties the copper under a pad to the pad's own value through the solder.
fn pad_ties(sheet: &Sheet, first: usize, c: &Contact, joint: f64) -> Vec<Entry> {
    let node = c.node as u32;
    let mut out = Vec::new();
    let mut whole = 0.0;
    sheet.overlay(&c.outlines, |i, clip| {
        let cell = &sheet.cells[i];
        let sq = sheet.square(cell);
        let (mut among, mut own) = ([[0.0; 4]; 4], [0.0; 4]);
        for (p, w) in quadrature_or_full(clip, sq) {
            if !sheet.alone(i) && !cell.holds(sq, p) {
                continue;
            }
            let g = w * (sq.side * 1e-9).powi(2) / joint;
            let n = corner_weights(p);
            whole += g;
            for a in 0..4 {
                own[a] += g * n[a];
                (0..4).for_each(|b| among[a][b] += g * n[a] * n[b]);
            }
        }
        for (&n, own) in cell.nodes.iter().zip(own) {
            for &(i, w) in sheet.ties(n) {
                let i = i + first as u32;
                out.extend([(i, node, -w * own), (node, i, -w * own)]);
            }
        }
        sheet.scatter(&cell.nodes, &among, |i, j, v| {
            out.push((i + first as u32, j + first as u32, v))
        });
    });
    out.push((node, node, whole));
    out
}

// ---- Results ----

/// How one source did.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceResult {
    pub name: String,
    pub amps: f64,
    /// Volts at its own pins, under load.
    pub volts: f64,
}

/// How one load did.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadResult {
    pub name: String,
    pub amps: f64,
    /// Volts that reach it, between its supply and ground pins.
    pub volts: f64,
    /// Volts at its worst pair of pins.
    pub worst_volts: f64,
    pub at: Point,
}

/// Current through one plated hole.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleResult {
    pub at: Point,
    pub net: NetId,
    /// False for a part's own pin.
    pub via: bool,
    /// The most that flows between any two of its layers.
    pub amps: f64,
    /// Amps per square millimetre of plating.
    pub density: f64,
    pub drill_mm: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerLoss {
    pub net: NetId,
    pub layer: LayerId,
    pub watts: f64,
}

/// One of the worst places, with the reason in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub at: Point,
    /// `None` for a hole.
    pub layer: Option<LayerId>,
    pub net: NetId,
    /// Amps per square millimetre.
    pub density: f64,
    pub cause: String,
}

#[derive(Clone, Debug, Default)]
pub struct Power {
    pub sources: Vec<SourceResult>,
    pub loads: Vec<LoadResult>,
    /// Lost in copper, holes and connections.
    pub loss: f64,
    pub layers: Vec<LayerLoss>,
    pub hole_loss: f64,
    pub holes: Vec<HoleResult>,
    /// Amps across each neck of the setup, in the same order.
    pub necks: Vec<f64>,
    /// Densest first, a few on each net.
    pub worst: Vec<Place>,
    /// Volts and current density over each net and layer.
    pub maps: Vec<Map>,
    /// Estimated error of the voltage drops, as a share of them.
    pub error: f64,
    /// Current in minus current out, as a share of the current. Checked on every solve.
    pub imbalance: f64,
}

/// What the picture of a solved mesh is made of.
pub(crate) struct Solved {
    pub power: Power,
    /// Squares to split for a better answer.
    pub split: HashMap<(NetId, usize), HashSet<Key>>,
    /// Watts lost in the copper: (layer, place, watts).
    pub heat: Vec<(usize, Xy, f64)>,
}

struct SheetResult {
    map: Map,
    watts: f64,
    /// Estimated error of each cell, in watts.
    errors: Vec<f64>,
    heat: Vec<(usize, Xy, f64)>,
}

impl Model {
    pub(crate) fn squares(&self) -> usize {
        self.sheets.iter().map(|s| s.sheet.cells.len()).sum()
    }

    fn measure(&self, s: &Sheeted, rest: &[f64], x: &[f64], warm: &Warmth) -> SheetResult {
        let nodes = s.sheet.spread_out(&x[s.first..s.first + s.sheet.free]);
        let sheet = &s.sheet;
        let mut out = SheetResult {
            map: Map::new(
                self.stack.copper[s.layer].id,
                Some(s.net),
                s.sheet.clone(),
                vec![],
                vec![],
            ),
            watts: 0.0,
            errors: sheet.roughness(&nodes),
            heat: Vec::with_capacity(sheet.cells.len()),
        };
        let mut density = Vec::with_capacity(sheet.cells.len());
        let thick = self.stack.copper[s.layer].thickness;
        for (c, error) in sheet.cells.iter().zip(&mut out.errors) {
            let v = c.nodes.map(|n| nodes[n as usize]);
            let sq = sheet.square(c);
            let mid = [c.moments[1] / c.moments[0], c.moments[2] / c.moments[0]];
            let g = slope(v, mid).map(|g| g / sq.side);
            let at = sheet.middle(c);
            let sigma = self.sheet_siemens(s.layer, warm.at(s.layer, at));
            *error *= sigma;
            // Amps per metre of width, over the thickness, per square millimetre.
            density.push((sigma * g[0].hypot(g[1]) * 1e9 / thick * 1e-6) as f32);
            let k = stiffness(&c.moments);
            let watts: f64 = (0..4)
                .map(|a| v[a] * (0..4).map(|b| k[a][b] * v[b]).sum::<f64>())
                .sum::<f64>()
                * sigma;
            out.watts += watts.max(0.0);
            out.heat.push((s.layer, at, watts.max(0.0)));
        }
        out.map.nodes = nodes.iter().map(|v| rest[s.first] + v).collect();
        out.map.density = density;
        out
    }

    /// Turns the solved values into answers.
    pub(crate) fn results(&self, board: &Board, setup: &Setup, x: &[f64], amps: &[f64], warm: &Warmth) -> Solved {
        let rest = self.at_rest(setup);
        let sheets: Vec<SheetResult> = self
            .sheets
            .par_iter()
            .map(|s| self.measure(s, &rest, x, warm))
            .collect();
        let mut power = Power::default();
        for (s, ends) in setup.sources.iter().zip(&self.sources) {
            let (still, drop) = (self.across(ends, &rest), self.across(ends, x));
            let volts = still + drop;
            let amps = (s.volts - still - drop) / s.ohms.max(NOTHING);
            power.sources.push(SourceResult {
                name: s.name.clone(),
                amps,
                volts,
            });
        }
        for ((ends, &amps), i) in self.loads.iter().zip(amps).zip(0..) {
            let volts = self.across(ends, &rest) + self.across(ends, x);
            let volts_at = |c: usize| rest[self.contacts[c].node] + x[self.contacts[c].node];
            let at = |pins: &[usize]| pins.iter().map(|&c| volts_at(c)).collect::<Vec<_>>();
            let low = at(&ends.from).into_iter().fold(f64::MAX, f64::min);
            let high = at(&ends.to).into_iter().fold(f64::MIN, f64::max);
            power.loads.push(LoadResult {
                name: setup.loads.get(i).map_or(String::new(), |l| l.name.clone()),
                amps,
                volts,
                worst_volts: low - if ends.to.is_empty() { 0.0 } else { high },
                at: self.contacts[ends.from[0]].at,
            });
        }
        let drawn: f64 = amps.iter().sum();
        // Parts that only pass current on give nothing themselves.
        let real = setup.sources.iter().zip(&power.sources).filter(|(s, _)| s.volts != 0.0);
        let given: f64 = real.map(|(_, r)| r.amps).sum();
        power.imbalance = if drawn > 0.0 {
            (given - drawn).abs() / drawn
        } else {
            0.0
        };

        let plating = self.setup.copper.plating_um * 1e-6;
        let mut heat = Vec::new();
        for h in &self.holes {
            let mut most: f64 = 0.0;
            for w in h.nodes.windows(2) {
                let t = warm.at(w[0].0, [h.at.x as f64, h.at.y as f64]);
                let amps = (x[w[0].1] - x[w[1].1]) / self.barrel(h, w[0].0, w[1].0, t).max(NOTHING);
                let watts = amps * (x[w[0].1] - x[w[1].1]);
                power.hole_loss += watts;
                most = most.max(amps.abs());
                heat.extend([w[0].0, w[1].0].map(|l| (l, [h.at.x as f64, h.at.y as f64], watts / 2.0)));
            }
            if h.nodes.len() > 1 {
                power.holes.push(HoleResult {
                    at: h.at,
                    net: h.net,
                    via: h.via,
                    amps: most,
                    density: most / (h.section(plating) * 1e6),
                    drill_mm: h.drill * 1e-6,
                });
            }
        }
        power.holes.sort_by(|a, b| b.density.total_cmp(&a.density));

        let total: f64 = sheets.iter().map(|s| s.watts).sum::<f64>();
        let wrong: f64 = sheets.iter().flat_map(|s| &s.errors).sum();
        let all = total + power.hole_loss;
        power.error = if all > 0.0 { CAUTION * wrong / all } else { 0.0 };
        let parts: Vec<(&Sheet, &[f64], f64)> = self
            .sheets
            .iter()
            .zip(&sheets)
            .map(|(s, r)| (&*s.sheet, &r.errors[..], FINEST))
            .collect();
        let marks = worst_squares(&parts);
        let split = self
            .sheets
            .iter()
            .map(|s| (s.net, s.layer))
            .zip(marks)
            .filter(|m| !m.1.is_empty())
            .collect();
        power.loss = all;
        for t in &self.ties {
            let drop = |i: u32| x[i as usize];
            let own: f64 = t.entries.iter().map(|&(i, j, g)| g * drop(i) * drop(j)).sum();
            let watts = own * self.strength(t, warm);
            power.loss += watts;
            heat.push((t.layer, t.at, watts));
        }
        power.necks = setup
            .necks
            .iter()
            .map(|n| self.across_neck(board, n, x, warm))
            .collect();
        for (s, r) in self.sheets.iter().zip(sheets) {
            power.layers.push(LayerLoss {
                net: s.net,
                layer: self.stack.copper[s.layer].id,
                watts: r.watts,
            });
            heat.extend(r.heat);
            power.maps.push(r.map);
        }
        power.worst = crate::places::worst(board, &power);
        Solved { power, split, heat }
    }

    /// Amps across a line. Exact for the mesh: it counts what flows from the corners on one side to
    /// those on the other.
    fn across_neck(&self, board: &Board, neck: &crate::setup::Neck, x: &[f64], warm: &Warmth) -> f64 {
        let net = board.net(&neck.net);
        let layer = self.stack.copper.iter().position(|c| c.name == neck.layer);
        let Some(s) = self
            .sheets
            .iter()
            .find(|s| Some(s.net) == net && Some(s.layer) == layer)
        else {
            return 0.0;
        };
        let nodes = s.sheet.spread_out(&x[s.first..s.first + s.sheet.free]);
        let [a, b] = neck.ends.map(|p| [p.x as f64, p.y as f64]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        let side = |p: Xy| (d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / length;
        let along = |p: Xy| (d[0] * (p[0] - a[0]) + d[1] * (p[1] - a[1])) / length;
        // A corner halfway along a larger square's side takes the mean of that side's ends, as its
        // value does.
        let mut step = vec![f64::NAN; s.sheet.free];
        for c in &s.sheet.cells {
            let sq = s.sheet.square(c);
            for (k, &n) in c.nodes.iter().enumerate() {
                if let [(i, _)] = s.sheet.ties(n) {
                    let p = sq.corner(k);
                    step[*i as usize] = (side(p) > 0.0) as u8 as f64;
                }
            }
        }
        let step = s.sheet.spread_out(&step);
        let mut amps = 0.0;
        for c in &s.sheet.cells {
            let sq = s.sheet.square(c);
            // A large square can reach past the neck's end, so the middle of its copper decides.
            let mid = s.sheet.middle(c);
            if !(0.0..=length).contains(&along(mid)) || side(mid).abs() > 3.0 * sq.side {
                continue;
            }
            let k = stiffness(&c.moments);
            let sigma = self.sheet_siemens(s.layer, warm.at(s.layer, mid));
            for a in 0..4 {
                let flow: f64 = (0..4).map(|b| k[a][b] * nodes[c.nodes[b] as usize]).sum();
                amps += sigma * flow * step[c.nodes[a] as usize];
            }
        }
        amps.abs()
    }
}

/// What loads draw at given voltages.
pub(crate) fn demand(setup: &Setup, volts: impl Fn(usize) -> f64) -> Vec<f64> {
    let one = |(i, l): (usize, &crate::setup::Load)| match l.draws {
        Demand::Amps(a) => a,
        Demand::Watts(0.0) => 0.0,
        Demand::Watts(w) => w / volts(i),
    };
    setup.loads.iter().enumerate().map(one).collect()
}

/// A solved mesh, ready to solve again and again.
pub(crate) struct Ready {
    pub model: Model,
    matrix: Csr<f64>,
    grid: Multigrid,
    /// The drop of every value from its voltage at rest.
    pub x: Vec<f64>,
    /// Watts lost at the last solve, so that a good first guess ends early.
    pub known: f64,
}

impl Ready {
    pub(crate) fn new(model: Model, warm: &Warmth, old: Option<Ready>, control: &Control) -> Result<Self, Failure> {
        control.now("Preparing the equations")?;
        let matrix = model.matrix(warm);
        control.check()?;
        let grid = Multigrid::new(&matrix, control)?;
        let mut x = vec![0.0; model.size];
        let known = old.as_ref().map_or(0.0, |o| o.known);
        if let Some(old) = old {
            model.guess_from(&old.model, &old.x, &mut x);
        }
        Ok(Self {
            model,
            matrix,
            grid,
            x,
            known,
        })
    }

    /// Takes the resistance of the copper at new temperatures. The old multigrid still fits.
    pub(crate) fn warm(&mut self, warm: &Warmth) {
        self.matrix = self.model.matrix(warm);
    }

    /// Solves for one amp between two spots.
    pub(crate) fn solve_one(&mut self, control: &Control) -> Result<(), Failure> {
        let b = self.model.drive(&Setup::default(), &[], &[1.0]);
        equations::solve(&self.matrix, &self.grid, &b, &mut self.x, GOAL, self.known, control).map(|_| ())
    }

    /// Solves for the loads of a setup, repeating while constant-power loads settle. Gives what
    /// each load draws.
    pub(crate) fn solve(&mut self, setup: &Setup, control: &Control) -> Result<Vec<f64>, Failure> {
        control.now("Solving the currents")?;
        let rest = self.model.at_rest(setup);
        let model = &self.model;
        let draws = |x: &[f64]| {
            demand(setup, |i| {
                model.across(&model.loads[i], &rest) + model.across(&model.loads[i], x)
            })
        };
        let mut known = self.known;
        let mut amps = draws(&self.x);
        let changes = setup
            .loads
            .iter()
            .any(|l| matches!(l.draws, Demand::Watts(w) if w > 0.0));
        for _ in 0..60 {
            if let Some(i) = amps.iter().position(|a| !a.is_finite() || *a < 0.0) {
                // The next try must not start from here.
                self.x.fill(0.0);
                return Err(Failure::Problems(vec![too_much(setup, i)]));
            }
            let b = model.drive(setup, &rest, &amps);
            let done = equations::solve(&self.matrix, &self.grid, &b, &mut self.x, GOAL, known, control)?;
            known = known.max(done.energy);
            if !changes {
                return Ok(amps);
            }
            let next = draws(&self.x);
            let moved = next
                .iter()
                .zip(&amps)
                .map(|(a, b)| (a - b).abs() / b.abs().max(1e-12))
                .fold(0.0, f64::max);
            if moved < 1e-6 {
                return Ok(amps);
            }
            amps = next;
        }
        self.x.fill(0.0);
        let i = setup
            .loads
            .iter()
            .position(|l| matches!(l.draws, Demand::Watts(_)))
            .unwrap_or(0);
        Err(Failure::Problems(vec![too_much(setup, i)]))
    }
}

fn too_much(setup: &Setup, load: usize) -> Problem {
    Problem::new(format!(
        "{} asks for more power than this copper can deliver. Lower its power, or widen its copper.",
        setup.loads[load].name
    ))
}

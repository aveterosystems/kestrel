//! Steady temperature of the whole board.
//!
//! Every copper layer has a mesh of its own, on which copper that does not touch stays apart, so
//! heat never crosses a gap for free. Between the layers lie planes of laminate. Copper hands heat
//! to the laminate above and below it, plated holes join the layers, and heat leaves by both faces
//! and the edges.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::PI;
use std::sync::Arc;

use ecad_model::{Board, LayerId, PadKind, Point, Rect};
use i_overlay::core::fill_rule::FillRule;
use rayon::prelude::*;

use crate::air::{films, radiated};
use crate::control::Control;
use crate::copper::{self, Outlines};
use crate::equations::{self, Csr, Entry, Multigrid};
use crate::map::Map;
use crate::mesh::{
    CAUTION, Hint, Key, Sheet, Sizes, Square, Xy, corner_weights, quadrature_or_full, stiffness, worst_squares,
};
use crate::outline::outline;
use crate::power::{Hole, SIZES, find_part, holes, ring_ties};
use crate::setup::Setup;
use crate::stack::{Stack, odd_holes, unfilled};
use crate::{Failure, Problem};

/// W/mK. Foil and plating are slightly below pure copper's 401.
const COPPER: f64 = 390.0;
/// Laminate thicker than this gets more than one plane, in metres.
const SLICE: f64 = 0.25e-3;
/// W/mK of tin and silver solder.
const SOLDER: f64 = 58.0;
/// Squares are never smaller than this, in nanometres: of copper, and of laminate, where the
/// distance between planes blurs anything smaller.
const FINEST: [f64; 2] = [8e3, 1e5];
const GOAL: f64 = 1e-6;
/// The share by which the board is warmed to see how its cooling follows.
const STEP: f64 = 0.01;

/// For the laminate, where nothing changes quickly.
const BOARD: Sizes = Sizes {
    largest: 2e6,
    smallest: 1e6,
};

/// A plane of laminate, halfway through a slab.
#[derive(Clone, Copy)]
struct Plane {
    /// Metres from it to either face of its slab.
    half: f64,
    /// Metres down, as in [`crate::stack::CopperLayer`].
    depth: f64,
}

/// Laminate planes from top to bottom, and those next to each copper layer.
struct Planes {
    all: Vec<Plane>,
    above: Vec<Option<usize>>,
    below: Vec<Option<usize>>,
}

/// A piece of surface that loses heat.
#[derive(Clone, Copy)]
struct Face {
    value: u32,
    m2: f64,
    /// m²K/W between the value and the surface itself.
    inner: f64,
    way: usize,
}

const TOP: usize = 0;
const BOTTOM: usize = 1;
const EDGE: usize = 2;
const CASE: usize = 3;

struct Heated {
    name: String,
    /// The value inside the part, when its thermal figures are known.
    junction: Option<usize>,
    /// (value, share) of the pads' area.
    under: Vec<(u32, f64)>,
    at: Point,
}

pub(crate) struct Model {
    planes: Planes,
    /// The copper of each layer, and where its values start.
    copper: Vec<(Arc<Sheet>, usize)>,
    /// The mesh all laminate planes share, and where the values of the first one start.
    board: (Arc<Sheet>, usize),
    size: usize,
    /// Where holes and parts start.
    extras: usize,
    /// Everything but the cooling.
    base: Csr<f64>,
    faces: Vec<Face>,
    parts: Vec<Heated>,
    /// Square metres of one face, and metres along the board and around it, for the cooling.
    face_m2: f64,
    length: f64,
    girth: f64,
}

/// What stays the same however fine the mesh is.
pub(crate) struct Shape {
    stack: Stack,
    outline: Outlines,
    copper: Vec<Outlines>,
    holes: Vec<Hole>,
    /// A warning about areas that were taken as bare.
    pub empty: Option<String>,
}

impl Shape {
    pub(crate) fn new(board: &Board, setup: &Setup, control: &Control) -> Result<Self, Failure> {
        let stack = Stack::new(board, setup).map_err(Failure::Problems)?;
        let mut problems = unfilled(board, None);
        // An area without copper on a board that has been filled most likely had no room for any.
        let mut empty = None;
        if board.zones.iter().any(|z| !z.fills.is_empty()) && !problems.is_empty() {
            let nets = board
                .zones
                .iter()
                .filter(|z| z.keepout.is_none() && z.fills.is_empty())
                .map(|z| z.net);
            let nets: BTreeSet<&str> = nets
                .filter_map(|n| Some(&*board.nets.get(n.0 as usize)?.name))
                .collect();
            empty = Some(format!(
                "Some copper areas hold no copper, on {}. If that is wrong, fill all areas and run again.",
                nets.into_iter().collect::<Vec<_>>().join(", ")
            ));
            problems.clear();
        }
        problems.extend(odd_holes(board, None));
        for p in &setup.parts {
            match find_part(board, &p.part) {
                None => problems.push(Problem::new(format!(
                    "This board has no part called {}. Pick another one in the setup.",
                    p.part
                ))),
                Some(fp) => {
                    let on_copper = |l| {
                        fp.pads
                            .iter()
                            .any(|p| p.kind != PadKind::Unplated && p.layers.contains(l))
                    };
                    if !stack.copper.iter().any(|c| on_copper(c.id)) {
                        problems.push(Problem::new(format!(
                            "{} has no pads on copper, so its heat has no way into the board.",
                            p.part
                        )));
                    }
                }
            }
        }
        let outline = outline(board).map_err(|p| problems.push(p));
        let Ok(outline) = outline else {
            return Err(Failure::Problems(problems));
        };
        if !problems.is_empty() {
            return Err(Failure::Problems(problems));
        }
        control.now("Reading the copper")?;
        let copper: Vec<Outlines> = stack
            .copper
            .par_iter()
            .map(|c| copper::on_layer(board, c.id, None))
            .collect();
        control.check()?;
        let holes = holes(board, &stack, |_| true);
        Ok(Self {
            stack,
            outline,
            copper,
            holes,
            empty,
        })
    }
}

fn planes(stack: &Stack, slice: f64) -> Planes {
    let mut out = Planes {
        all: vec![],
        above: vec![],
        below: vec![],
    };
    let slab = |all: &mut Vec<Plane>, top: f64, thickness: f64| {
        let n = (thickness / slice).ceil() as usize;
        let half = thickness / n as f64 / 2.0;
        let depth = |i: usize| top + (2 * i + 1) as f64 * half;
        all.extend((0..n).map(|i| Plane { half, depth: depth(i) }));
    };
    let first = stack.copper.first().map_or(0.0, |c| c.depth - c.thickness / 2.0);
    slab(&mut out.all, first - stack.bare[0], stack.bare[0]);
    for (l, c) in stack.copper.iter().enumerate() {
        out.above.push(out.all.len().checked_sub(1));
        let from = out.all.len();
        let thickness = stack.gaps.get(l).copied().unwrap_or(stack.bare[1]);
        slab(&mut out.all, c.depth + c.thickness / 2.0, thickness);
        out.below.push((out.all.len() > from).then_some(from));
    }
    out
}

/// Square metres of some copper, or of the whole mesh, that belong to each free value.
fn lumps(sheet: &Sheet, rings: Option<&Outlines>) -> Vec<f64> {
    let mut out = vec![0.0; sheet.free];
    let mut take = |i: usize, clip: Option<&crate::mesh::Clip>| {
        let cell = &sheet.cells[i];
        let sq = sheet.square(cell);
        let mut own = [0.0; 4];
        for (p, w) in quadrature_or_full(clip, sq) {
            let n = corner_weights(p);
            (0..4).for_each(|a| own[a] += w * n[a]);
        }
        for (&n, own) in cell.nodes.iter().zip(own) {
            for (j, w) in shares(sheet, n) {
                out[j as usize] += w * own * (sq.side * 1e-9).powi(2);
            }
        }
    };
    match rings {
        Some(rings) => sheet.overlay(rings, take),
        None => (0..sheet.cells.len()).for_each(|i| take(i, sheet.cells[i].clip.as_deref())),
    }
    out
}

impl Model {
    pub(crate) fn new(
        board: &Board,
        setup: &Setup,
        shape: &Shape,
        split: &[HashSet<Key>],
        half: f64,
        control: &Control,
    ) -> Result<Self, Failure> {
        control.now("Fitting squares to the board")?;
        let stack = &shape.stack;
        let layers = stack.copper.len();
        // Where heat enters, the mesh starts out fine.
        let mut hints: Vec<Vec<Hint>> = vec![vec![]; layers + 1];
        for p in &setup.parts {
            for (layer, rings) in part_pads(board, stack, &p.part) {
                for r in rings.into_iter().map(Rect::around) {
                    let short = (r.max.x - r.min.x).min(r.max.y - r.min.y) as f64;
                    let mut hint = |to: usize, side: f64| {
                        hints[to].push(Hint {
                            min: [r.min.x as f64, r.min.y as f64],
                            max: [r.max.x as f64, r.max.y as f64],
                            side: side * half,
                        })
                    };
                    // The temperature bends within a heated pad, more so the larger it is.
                    hint(layer, (short / 16.0).max(2.5e5).min(short / 4.0).max(FINEST[0]));
                    hint(layers, short.clamp(3e5, 2e6));
                }
            }
        }
        let none = HashSet::new();
        let mut sheets: Vec<Sheet> = (0..=layers)
            .into_par_iter()
            .map(|l| {
                let (rings, sizes) = if l < layers {
                    (&shape.copper[l], SIZES)
                } else {
                    (&shape.outline, BOARD)
                };
                Sheet::new(rings, sizes.times(half), &hints[l], split.get(l).unwrap_or(&none))
            })
            .collect();
        control.check()?;
        let whole = sheets.pop().unwrap_or_default();
        let mut size = 0;
        let mut copper = Vec::new();
        for s in sheets {
            let free = s.free;
            copper.push((s, size));
            size += free;
        }
        let planes = planes(stack, SLICE * half);
        let first = size;
        size += planes.all.len() * whole.free;
        let extras = size;
        let laminate = |plane: usize, i: u32| (first + plane * whole.free) as u32 + i;
        let along = setup.laminate.along;
        let k = setup.laminate.through;

        // Along the copper, and along the laminate.
        let sheet_entries = |s: &Sheet, first: usize, k: f64| {
            let mut e: Vec<Entry> = Vec::with_capacity(s.cells.len() * 18);
            for c in &s.cells {
                let m = stiffness(&c.moments).map(|row| row.map(|v| v * k));
                s.scatter(&c.nodes, &m, |i, j, v| e.push((i + first as u32, j + first as u32, v)));
            }
            e
        };
        let mut entries: Vec<Entry> = copper
            .par_iter()
            .enumerate()
            .flat_map_iter(|(l, (s, first))| sheet_entries(s, *first, COPPER * stack.copper[l].thickness))
            .collect();
        let once = sheet_entries(&whole, first, along);
        for (p, plane) in planes.all.iter().enumerate() {
            let down = (p * whole.free) as u32;
            entries.extend(once.iter().map(|&(i, j, v)| (i + down, j + down, v * 2.0 * plane.half)));
        }
        drop(once);

        let tied = |a: u32, b: u32, g: f64| [(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)];
        let mut tie = |a: u32, b: u32, g: f64| entries.extend(tied(a, b, g));
        let everywhere = lumps(&whole, None);
        // Within a slab of several planes.
        let touching: HashSet<usize> = planes.below.iter().flatten().copied().collect();
        for p in 1..planes.all.len() {
            if !touching.contains(&p) {
                let g = k / (planes.all[p - 1].half + planes.all[p].half);
                everywhere
                    .iter()
                    .zip(0..)
                    .for_each(|(m2, i)| tie(laminate(p - 1, i), laminate(p, i), g * m2));
            }
        }
        let touch = |(l, (s, first)): (usize, &(Sheet, usize))| {
            control.check()?;
            let mut loose: Vec<Entry> = Vec::new();
            let mut faces: Vec<Face> = Vec::new();
            let mut face = |value: u32, m2: f64, inner: f64, way: usize| faces.push(Face { value, m2, inner, way });
            let near = [(planes.above[l], TOP), (planes.below[l], BOTTOM)];
            // Copper to the laminate it lies on, or to the air.
            let (corners, pieces) = contacts(s, &whole);
            for (plane, way) in near {
                control.check()?;
                let Some(plane) = plane else {
                    let own = lumps(s, None).into_iter().zip(*first as u32..);
                    own.for_each(|(m2, i)| face(i, m2, 0.0, way));
                    continue;
                };
                let half = planes.all[plane].half;
                // Laminate that conducts better sideways acts like thicker, even laminate.
                let fringe = fringe(s, &shape.copper[l], half * (along / k).sqrt());
                let (mut edges, mut pieces) = (no_lumps(s), pieces.clone());
                for (i, m2, at) in fringe {
                    let (cell, under) = (&s.cells[i as usize], whole.near(at));
                    let sq = s.square(cell);
                    if under.is_some_and(|c| whole.square(&whole.cells[c]).side < sq.side) {
                        pieces.push((i, m2, at));
                        continue;
                    }
                    let weights = corner_weights(sq.local(at).map(|v| v.clamp(0.0, 1.0)));
                    for (&n, w) in cell.nodes.iter().zip(weights) {
                        gather(&mut edges[n as usize], m2 * w, at);
                    }
                }
                let corners = [&corners[..], &edges].concat();
                let firsts = [*first as u32, laminate(plane, 0)];
                bond(s, &whole, firsts, &corners, &pieces, k / half, &mut loose);
            }
            // Laminate to laminate, or to the air, where there is no copper.
            let covered = lumps(&whole, Some(&shape.copper[l]));
            for (i, (all, covered)) in (0..).zip(everywhere.iter().zip(covered)) {
                let bare = (all - covered).max(0.0);
                match (planes.above[l], planes.below[l]) {
                    (Some(a), Some(b)) => {
                        let far = planes.all[a].half + planes.all[b].half + stack.copper[l].thickness;
                        loose.extend(tied(laminate(a, i), laminate(b, i), k / far * bare));
                    }
                    (Some(p), None) => face(laminate(p, i), bare, planes.all[p].half / k, BOTTOM),
                    (None, Some(p)) => face(laminate(p, i), bare, planes.all[p].half / k, TOP),
                    (None, None) => {}
                }
            }
            Ok((loose, faces))
        };
        let touched: Vec<_> = copper
            .par_iter()
            .enumerate()
            .map(touch)
            .collect::<Result<_, Failure>>()?;
        let (mut loose, mut faces) = (Vec::new(), Vec::new());
        for (ties, open) in touched {
            loose.extend(ties);
            faces.extend(open);
        }
        let mut face = |value: u32, m2: f64, inner: f64, way: usize| faces.push(Face { value, m2, inner, way });
        for (bare, plane, way) in [
            (stack.bare[0], 0, TOP),
            (stack.bare[1], planes.all.len().max(1) - 1, BOTTOM),
        ] {
            if bare > 0.0 {
                let inner = planes.all[plane].half / k;
                everywhere
                    .iter()
                    .zip(0..)
                    .for_each(|(&m2, i)| face(laminate(plane, i), m2, inner, way));
            }
        }

        control.check()?;
        // Plated holes, with a value of their own on every layer whose copper they meet.
        let plating = setup.copper.plating_um * 1e-6;
        let mut crowds: Vec<HashMap<usize, f64>> = vec![HashMap::new(); layers + 1];
        for h in &shape.holes {
            if let Some(cell) = whole.beneath(h.middle()) {
                *crowds[layers].entry(cell).or_default() += 1.0;
            }
            for l in h.layers.clone() {
                if let Some(cell) = copper[l].0.beneath(h.middle()) {
                    *crowds[l].entry(cell).or_default() += 1.0;
                }
            }
        }
        let ring = |h: &Hole, l: usize, s: &Sheet, first: usize| {
            let own = s.beneath(h.middle()).and_then(|c| crowds[l].get(&c));
            ring_ties(s, first, h, own.copied().unwrap_or(1.0))
        };
        // For each hole, its ties to the copper it meets and to one plane of laminate.
        type Met = (Vec<(usize, Vec<Entry>)>, Vec<Entry>);
        let met: Vec<Met> = shape
            .holes
            .par_iter()
            .map(|h| {
                let on = |l: usize| Some((l, ring(h, l, &copper[l].0, copper[l].1)?));
                let met: Vec<_> = h.layers.clone().filter_map(on).collect();
                let wall = if met.len() > 1 {
                    ring(h, layers, &whole, first)
                } else {
                    None
                };
                (met, wall.unwrap_or_default())
            })
            .collect();
        for (h, (met, wall)) in shape.holes.iter().zip(met).filter(|h| h.1.0.len() > 1) {
            let radius = h.drill * 1e-9 / 2.0;
            let fill = if h.via { 0.0 } else { SOLDER * PI * radius * radius };
            let conduct = COPPER * h.section(plating) + fill;
            let mut above: Option<usize> = None;
            for (layer, ring) in met {
                let node = size as u32;
                size += 1;
                let real = |i: u32| if i == u32::MAX { node } else { i };
                let sheet = COPPER * stack.copper[layer].thickness;
                loose.extend(ring.into_iter().map(|(i, j, g)| (real(i), real(j), g * sheet)));
                let Some(above) = above.replace(layer) else { continue };
                let (top, bottom) = (stack.copper[above].depth, stack.copper[layer].depth);
                tie(node - 1, node, conduct / (bottom - top));
                // The wall also warms the laminate it goes through. Its temperature there lies
                // between those at the two layers.
                for (p, plane) in planes.all.iter().enumerate() {
                    let low = (plane.depth - top) / (bottom - top);
                    if !(0.0..1.0).contains(&low) {
                        continue;
                    }
                    let down = (p * whole.free) as u32;
                    let real = |i: u32| match i {
                        u32::MAX => [(node - 1, 1.0 - low), (node, low)],
                        i => [(i + down, 1.0), (i + down, 0.0)],
                    };
                    for &(i, j, g) in &wall {
                        let g = g * along * 2.0 * plane.half;
                        for (i, v) in real(i) {
                            let pairs = real(j).map(|(j, w)| (i, j, g * v * w));
                            loose.extend(pairs.into_iter().filter(|e| e.2 != 0.0));
                        }
                    }
                }
            }
        }

        control.check()?;
        let mut parts = Vec::new();
        for p in &setup.parts {
            let pads = part_pads(board, stack, &p.part);
            let mut under: Vec<(u32, f64)> = Vec::new();
            for (layer, rings) in &pads {
                let (s, first) = &copper[*layer];
                s.overlay(rings, |i, clip| {
                    let cell = &s.cells[i];
                    let sq = s.square(cell);
                    for (at, w) in quadrature_or_full(clip, sq) {
                        if s.alone(i) || cell.holds(sq, at) {
                            let near = spread(s, cell.nodes, at).into_iter();
                            under.extend(near.map(|(j, v)| (*first as u32 + j, v * w * sq.side * sq.side)));
                        }
                    }
                });
            }
            merge(&mut under);
            let total: f64 = under.iter().map(|u| u.1).sum();
            under.iter_mut().for_each(|u| u.1 /= total);
            if total.is_nan() || total <= 0.0 {
                return Err(Failure::Problems(vec![Problem::new(format!(
                    "The pads of {} hold no copper, so its heat has nowhere to go.",
                    p.part
                ))]));
            }
            let bounds = Rect::around(pads.iter().flat_map(|(_, r)| r).flatten().copied());
            let box_m2 = (bounds.max.x - bounds.min.x) as f64 * (bounds.max.y - bounds.min.y) as f64 * 1e-18;
            let junction = p.junction_to_board.map(|ohms| {
                let node = size as u32;
                size += 1;
                under.iter().for_each(|&(i, w)| tie(i, node, w / ohms));
                if let Some(ohms) = p.junction_to_case {
                    let m2 = p.case_mm2.map_or(box_m2, |a| a * 1e-6);
                    face(node, m2, ohms * m2, CASE);
                }
                node as usize
            });
            parts.push(Heated {
                name: p.part.clone(),
                junction,
                under,
                at: Point::new((bounds.min.x + bounds.max.x) / 2, (bounds.min.y + bounds.max.y) / 2),
            });
        }

        // The edges, in steps short enough to follow the mesh.
        let mut girth = 0.0;
        let mut rim = Vec::new();
        for ring in &shape.outline {
            for (i, &a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                let length = a.distance(b);
                girth += length * 1e-9;
                let n = (length / 2.5e5).ceil().max(1.0) as usize;
                for s in 0..n {
                    let t = (s as f64 + 0.5) / n as f64;
                    let at = |a: i64, b: i64| a as f64 + t * (b - a) as f64;
                    let near = spread_at(&whole, [at(a.x, b.x), at(a.y, b.y)]);
                    rim.extend(near.into_iter().map(|(i, w)| (i, w * length / n as f64 * 1e-9)));
                }
            }
        }
        merge(&mut rim);
        // The laminate stands in for the thin edges of the copper as well.
        let laminates: f64 = planes.all.iter().map(|p| 2.0 * p.half).sum();
        let coppers: f64 = stack.copper.iter().map(|c| c.thickness).sum();
        for (p, plane) in planes.all.iter().enumerate() {
            let tall = 2.0 * plane.half * (1.0 + coppers / laminates);
            rim.iter().for_each(|&(i, m)| face(laminate(p, i), m * tall, 0.0, EDGE));
        }
        control.check()?;
        entries.extend(loose);
        control.check()?;
        let base = Csr::from_entries(size, &entries);
        let face_m2: f64 = everywhere.iter().sum();
        Ok(Self {
            planes,
            copper: copper.into_iter().map(|(s, first)| (Arc::new(s), first)).collect(),
            board: (Arc::new(whole), first),
            size,
            extras,
            base,
            faces,
            parts,
            face_m2,
            length: face_m2.sqrt(),
            girth,
        })
    }

    pub(crate) fn squares(&self) -> usize {
        let copper: usize = self.copper.iter().map(|c| c.0.cells.len()).sum();
        copper + self.board.0.cells.len() * self.planes.all.len()
    }

    /// Every sheet with the place of its values: the copper, then each plane of laminate.
    fn sheets(&self) -> impl Iterator<Item = (&Sheet, usize)> {
        let (whole, first) = &self.board;
        let planes = (0..self.planes.all.len()).map(move |p| (&**whole, first + p * whole.free));
        self.copper.iter().map(|(s, first)| (&**s, *first)).chain(planes)
    }

    fn part_of<'a>(&self, (sheet, first): (&Sheet, usize), values: &'a [f64]) -> &'a [f64] {
        &values[first..first + sheet.free]
    }
}

/// Adds up shares of the same value.
fn merge(shares: &mut Vec<(u32, f64)>) {
    shares.sort_unstable_by_key(|s| s.0);
    shares.dedup_by(|b, a| {
        let same = a.0 == b.0;
        if same {
            a.1 += b.1;
        }
        same
    });
}

/// Square metres of copper at a place, for one of its corners or squares.
type Lump = (u32, f64, Xy);

/// An empty lump for each corner.
fn no_lumps(sheet: &Sheet) -> Vec<Lump> {
    (0..sheet.nodes() as u32).map(|n| (n, 0.0, [0.0; 2])).collect()
}

/// Adds some copper to a lump, which lies at the middle of all it holds.
fn gather(lump: &mut Lump, m2: f64, at: Xy) {
    lump.1 += m2;
    if lump.1 != 0.0 {
        (0..2).for_each(|k| lump.2[k] += (at[k] - lump.2[k]) * m2 / lump.1);
    }
}

/// Where copper touches the laminate: the share of each of its corners, and, for squares that lie on
/// smaller ones, the corners of pieces as small as those. Large squares would touch them in a few
/// points only.
fn contacts(copper: &Sheet, plane: &Sheet) -> (Vec<Lump>, Vec<Lump>) {
    let mut corners = no_lumps(copper);
    let mut pieces = Vec::new();
    let least = plane
        .cells
        .iter()
        .map(|c| plane.square(c).side)
        .fold(f64::MAX, f64::min);
    let finer = |sq: Square| {
        let quarter = |i| [0, 1].map(|k| (sq.corner(i)[k] + sq.mid()[k]) / 2.0);
        let side = |i| {
            plane
                .near(quarter(i))
                .map_or(f64::MAX, |c| plane.square(&plane.cells[c]).side)
        };
        sq.side > 1.5 * least && (0..4).any(|i| sq.side > 1.5 * side(i))
    };
    for (i, c) in (0..).zip(&copper.cells) {
        let whole = copper.square(c);
        let mut todo = vec![(whole, c.clip.as_deref().cloned())];
        while let Some((sq, clip)) = todo.pop() {
            if finer(sq) {
                let parts = clip.map_or([const { None }; 4], |c| c.quarters(sq.mid()).map(Some));
                let square = |i: usize| Square {
                    min: [0, 1].map(|k| (sq.min[k] + sq.corner(i)[k]) / 2.0),
                    side: sq.side / 2.0,
                };
                todo.extend(parts.into_iter().enumerate().map(|(i, part)| (square(i), part)));
                continue;
            }
            for (p, w) in quadrature_or_full(clip.as_ref(), sq) {
                let m2 = w * (sq.side * 1e-9).powi(2);
                let at = [0, 1].map(|k| sq.min[k] + p[k] * sq.side);
                if sq.side < whole.side {
                    pieces.push((i, m2, at));
                    continue;
                }
                for (&n, w) in c.nodes.iter().zip(corner_weights(p)) {
                    gather(&mut corners[n as usize], m2 * w, at);
                }
            }
        }
    }
    (corners, pieces)
}

/// Heat fans out from the edges of copper into the laminate, which squares and planes this coarse
/// cannot show. This much of the distance to the plane, added to the copper at each edge, makes a
/// strip agree within 4 % with the exact answer from half as wide as that distance upwards.
const FRINGE: f64 = 0.55;

/// Square metres that adds, along the edges of a sheet. Copper close by gets its share of the gap.
fn fringe(sheet: &Sheet, rings: &Outlines, apart: f64) -> Vec<Lump> {
    let reach = FRINGE * apart * 1e9;
    let one = |ring: &Vec<Point>| {
        let mut out = Vec::new();
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let (along, length) = ([(b.x - a.x) as f64, (b.y - a.y) as f64], a.distance(b));
            let n = (length / reach.max(1e5)).ceil() as usize;
            for s in 0..n {
                let t = (s as f64 + 0.5) / n as f64;
                let away = |d: f64| {
                    [
                        a.x as f64 + t * along[0] + d * along[1] / length,
                        a.y as f64 + t * along[1] - d * along[0] / length,
                    ]
                };
                let inside = |side: f64| sheet.find(away(side * 2e3));
                let Some((cell, out_there)) = inside(-1.0).map(|c| (c, 1.0)).or(inside(1.0).map(|c| (c, -1.0))) else {
                    continue;
                };
                let mut steps = (1..=12).map(|k| reach * k as f64 / 3.0);
                let gap = steps.find(|&d| sheet.find(away(out_there * d)).is_some());
                let wide = gap.map_or(reach, |g| reach * (g / (2.0 * reach)).tanh());
                out.push((cell as u32, length / n as f64 * wide * 1e-18, away(0.0)));
            }
        }
        out
    };
    rings.par_iter().flat_map_iter(one).collect()
}

/// Ties copper to a plane of laminate where they touch, `g` W/K for each square metre. Each lump is
/// tied to what the plane has at that very place. Ties to the plane's own corners around it would
/// carry heat sideways as well. `first` is where the values of the copper and of the plane start.
fn bond(
    copper: &Sheet,
    plane: &Sheet,
    first: [u32; 2],
    corners: &[Lump],
    pieces: &[Lump],
    g: f64,
    out: &mut Vec<Entry>,
) {
    let mut under: BTreeMap<usize, [[f64; 4]; 4]> = BTreeMap::new();
    let below = |at: Xy| {
        let cell = plane.near(at)?;
        let local = plane.square(&plane.cells[cell]).local(at);
        Some((cell, corner_weights(local.map(|v| v.clamp(0.0, 1.0)))))
    };
    let add = |k: &mut [[f64; 4]; 4], g: f64, a: [f64; 4], b: [f64; 4]| {
        (0..4).for_each(|i| (0..4).for_each(|j| k[i][j] += g * a[i] * b[j]));
    };
    // What one corner of the copper has to do with one of the plane.
    let cross = |out: &mut Vec<Entry>, own: u32, n: u32, g: f64| {
        for &(i, w) in copper.ties(own) {
            for &(j, v) in plane.ties(n) {
                let (i, j, g) = (first[0] + i, first[1] + j, -g * w * v);
                out.extend([(i, j, g), (j, i, g)]);
            }
        }
    };
    for &(corner, m2, at) in corners.iter().filter(|c| c.1 != 0.0) {
        let Some((cell, weights)) = below(at) else { continue };
        let own = copper.ties(corner);
        for &(i, w) in own {
            out.extend(own.iter().map(|&(j, v)| (first[0] + i, first[0] + j, g * m2 * w * v)));
        }
        for (&n, w) in plane.cells[cell].nodes.iter().zip(weights) {
            cross(out, corner, n, g * m2 * w);
        }
        add(under.entry(cell).or_default(), g * m2, weights, weights);
    }
    for run in pieces.chunk_by(|a, b| a.0 == b.0) {
        let cell = &copper.cells[run[0].0 as usize];
        let mut own = [[0.0; 4]; 4];
        let mut met: BTreeMap<usize, [[f64; 4]; 4]> = BTreeMap::new();
        for &(_, m2, at) in run {
            let Some((there, weights)) = below(at) else { continue };
            let here = corner_weights(copper.square(cell).local(at));
            add(&mut own, g * m2, here, here);
            add(met.entry(there).or_default(), g * m2, here, weights);
            add(under.entry(there).or_default(), g * m2, weights, weights);
        }
        copper.scatter(&cell.nodes, &own, |i, j, v| out.push((first[0] + i, first[0] + j, v)));
        for (there, k) in met {
            for (&a, row) in cell.nodes.iter().zip(k) {
                for (&b, g) in plane.cells[there].nodes.iter().zip(row) {
                    cross(out, a, b, g);
                }
            }
        }
    }
    for (cell, k) in under {
        plane.scatter(&plane.cells[cell].nodes, &k, |i, j, v| {
            out.push((first[1] + i, first[1] + j, v))
        });
    }
}

/// The copper outlines of a part's pads, by layer.
fn part_pads(board: &Board, stack: &Stack, part: &str) -> Vec<(usize, Outlines)> {
    let Some(fp) = find_part(board, part) else {
        return vec![];
    };
    let one = |(l, c): (usize, &crate::stack::CopperLayer)| {
        let mut rings = Outlines::new();
        for p in fp
            .pads
            .iter()
            .filter(|p| p.kind != PadKind::Unplated && p.layers.contains(c.id))
        {
            copper::pad(fp, p, &mut rings);
        }
        (!rings.is_empty()).then(|| (l, copper::join(&rings, FillRule::NonZero)))
    };
    stack.copper.iter().enumerate().filter_map(one).collect()
}

/// The free values a corner belongs to, by shares that are never below zero.
fn shares(sheet: &Sheet, node: u32) -> Vec<(u32, f64)> {
    let ties = sheet.ties(node);
    let total: f64 = ties.iter().map(|t| t.1.max(0.0)).sum();
    ties.iter()
        .filter(|t| t.1 > 0.0)
        .map(|&(i, w)| (i, w / total))
        .collect()
}

/// Shares of a place inside a square among the free values around it.
fn spread(sheet: &Sheet, nodes: [u32; 4], local: Xy) -> Vec<(u32, f64)> {
    let mut out: Vec<(u32, f64)> = Vec::with_capacity(8);
    let local = local.map(|v| v.clamp(0.0, 1.0));
    for (n, w) in nodes.into_iter().zip(corner_weights(local)).filter(|(_, w)| *w > 0.0) {
        for (i, s) in shares(sheet, n) {
            match out.iter_mut().find(|e| e.0 == i) {
                Some(e) => e.1 += w * s,
                None => out.push((i, w * s)),
            }
        }
    }
    out
}

/// The same for a place on the board. Just outside its edge, the nearest square answers.
fn spread_at(sheet: &Sheet, at: Xy) -> Vec<(u32, f64)> {
    let Some(cell) = sheet.near(at).map(|i| &sheet.cells[i]) else {
        return vec![];
    };
    spread(sheet, cell.nodes, sheet.square(cell).local(at))
}

pub(crate) fn too_hot() -> Failure {
    Failure::Problems(vec![Problem::new(
        "The board cannot shed this much heat. Lower the powers or currents, or add cooling, then run again.",
    )])
}

/// The temperature of one part.
#[derive(Clone, Debug, PartialEq)]
pub struct PartResult {
    pub part: String,
    pub at: Point,
    /// °C of the board under its pads, on average.
    pub board: f64,
    /// °C of the hottest spot under its pads.
    pub hottest: f64,
    /// °C inside the part, when its thermal figures are known.
    pub junction: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HotPlace {
    pub at: Point,
    pub layer: LayerId,
    pub celsius: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Heat {
    /// °C on each copper layer: first the board itself, then the copper, to be drawn in that order.
    pub maps: Vec<Map>,
    pub parts: Vec<PartResult>,
    /// Hottest first, some distance apart.
    pub hottest: Vec<HotPlace>,
    /// Watts put in by parts and by loss in the copper.
    pub from_parts: f64,
    pub from_copper: f64,
    /// Watts that leave by the top, the bottom, the edges and the cases of parts.
    pub out: [f64; 4],
    /// Estimated error of the temperature rise, as a share of it: an average over the board, from the
    /// squares. The slices of laminate add up to about 2 % near small hot pads.
    pub error: f64,
    /// Heat in minus heat out, as a share. Checked on every solve.
    pub imbalance: f64,
}

impl Heat {
    /// °C at a place on a copper layer, or `None` off the board.
    pub fn at(&self, layer: LayerId, p: Point) -> Option<f64> {
        let mut maps = self.maps.iter().rev().filter(|m| m.layer == layer);
        maps.find_map(|m| m.at(p)).map(|v| v.0)
    }
}

/// An answer to go on from.
pub(crate) struct State {
    pub rise: Vec<f64>,
    grid: Option<Multigrid>,
}

/// Watts lost in the copper: a place in [`Stack::copper`], where on it, and how much.
pub(crate) type Lost = (usize, Xy, f64);

impl Model {
    /// The first guess, from an earlier mesh when there is one.
    pub(crate) fn start(&self, old: Option<(&Model, &State)>) -> State {
        let mut rise = vec![0.0; self.size];
        if let Some((model, state)) = old {
            for ((s, first), (from, there)) in self.sheets().zip(model.sheets()) {
                let known = model.part_of((from, there), &state.rise);
                s.carry(from, known, &mut rise[first..first + s.free]);
            }
            // Holes and parts are the same in both, unless a layer was met by chance.
            if self.size - self.extras == model.size - model.extras {
                rise[self.extras..].copy_from_slice(&state.rise[model.extras..]);
            }
        }
        State { rise, grid: None }
    }

    /// Watts pushed into every value.
    fn push(&self, setup: &Setup, copper: &[Lost]) -> Vec<f64> {
        let mut b = vec![0.0; self.size];
        for (p, part) in setup.parts.iter().zip(&self.parts) {
            match part.junction {
                Some(j) => b[j] += p.watts,
                None => part.under.iter().for_each(|&(i, w)| b[i as usize] += w * p.watts),
            }
        }
        for &(layer, at, watts) in copper {
            let (s, first) = &self.copper[layer];
            spread_at(s, at)
                .into_iter()
                .for_each(|(i, w)| b[first + i as usize] += w * watts);
        }
        b
    }

    /// W/K from every face to the air, for a given temperature rise.
    fn cooling(&self, setup: &Setup, rise: &[f64]) -> Vec<f64> {
        let air = &setup.air;
        let (mut sum, mut all) = (0.0, 0.0);
        for f in self.faces.iter().filter(|f| f.way < EDGE) {
            sum += f.m2 * rise[f.value as usize];
            all += f.m2;
        }
        // The formulas are for the mean over a whole face. Taking them place by place would cool hot
        // spots better than published measurements show.
        let film = films(air, air.ambient_c + sum / all, self.length, self.face_m2, self.girth);
        let one = |f: &Face| {
            let rise = rise[f.value as usize];
            // The surface is a little cooler than the value inside.
            let mut surface = rise;
            let mut each = 0.0;
            for _ in 0..3 {
                let h = film[f.way % CASE] + radiated(air, air.ambient_c + surface);
                each = h / (1.0 + h * f.inner);
                surface = rise / (1.0 + h * f.inner);
            }
            each * f.m2
        };
        self.faces.par_iter().map(one).collect()
    }

    /// Solves for the temperature rise. The cooling depends on the temperature, so it repeats.
    /// Gives the cooling it settled on.
    pub(crate) fn solve(
        &self,
        setup: &Setup,
        copper: &[Lost],
        state: &mut State,
        control: &Control,
    ) -> Result<Vec<f64>, Failure> {
        control.now("Solving the temperatures")?;
        let b = self.push(setup, copper);
        let watts: f64 = b.iter().sum();
        if watts > 0.0 && state.rise.iter().all(|&v| v == 0.0) {
            // As warm as an even board would be.
            state.rise.fill((watts / (2.0 * self.face_m2) / 12.0).min(200.0));
        }
        let mut known: f64 = b.iter().zip(&state.rise).map(|(b, t)| b * t).sum();
        // The first turns only need to be as good as the cooling they start from.
        let mut goal = 1e-2;
        for _ in 0..40 {
            let cooling = self.cooling(setup, &state.rise);
            if cooling.iter().all(|&g| g <= 0.0) {
                return Err(Failure::Problems(vec![Problem::new(
                    "Nothing cools this board. Set some air flow, cooling or emissivity, then run again.",
                )]));
            }
            // Air and radiation carry more for each degree the warmer the board is. With that slope in
            // the equations two or three turns are enough.
            let warmer: Vec<f64> = state.rise.iter().map(|t| t * (1.0 + STEP)).collect();
            let warmer = self.cooling(setup, &warmer);
            let mut matrix = self.base.clone();
            let mut b = b.clone();
            for ((f, &g), more) in self.faces.iter().zip(&cooling).zip(warmer) {
                let slope = (more - g).max(0.0) / STEP;
                matrix.add_diagonal(f.value as usize, g + slope);
                b[f.value as usize] += slope * state.rise[f.value as usize];
            }
            // The mesh sets how hard the equations are, not the cooling, so one multigrid serves all.
            let grid = match state.grid.take() {
                Some(g) => g,
                None => Multigrid::new(&matrix, control)?,
            };
            let before = state.rise.clone();
            let done = equations::solve(&matrix, &grid, &b, &mut state.rise, goal, known, control);
            state.grid = Some(grid);
            known = known.max(done?.energy);
            let top = state.rise.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let moved = state.rise.iter().zip(&before).map(|(a, b)| (a - b).abs());
            let moved = moved.fold(0.0, f64::max);
            if !top.is_finite() || top > 3000.0 {
                state.rise.fill(0.0);
                return Err(too_hot());
            }
            if goal == GOAL && moved <= 1e-5 * top || watts == 0.0 {
                return Ok(cooling);
            }
            goal = GOAL.max(goal * 1e-2);
        }
        Err(Failure::NotSolved)
    }

    /// Temperature rise of a copper layer at a place.
    pub(crate) fn rise_at(&self, state: &State, layer: usize, at: Xy) -> f64 {
        let (s, first) = &self.copper[layer];
        let Some(cell) = s.near(at).map(|i| &s.cells[i]) else {
            return 0.0;
        };
        let w = corner_weights(s.square(cell).local(at));
        let one = |n: u32| -> f64 { s.ties(n).iter().map(|&(i, v)| v * state.rise[first + i as usize]).sum() };
        cell.nodes.iter().zip(w).map(|(&n, w)| w * one(n)).sum()
    }

    /// Turns the solved values into answers, with the squares to split for better ones: by copper
    /// layer, and last the laminate.
    pub(crate) fn results(
        &self,
        setup: &Setup,
        shape: &Shape,
        copper: &[Lost],
        cooling: &[f64],
        state: &State,
    ) -> (Heat, Vec<HashSet<Key>>) {
        let ambient = setup.air.ambient_c;
        let mut heat = Heat {
            from_parts: setup.parts.iter().map(|p| p.watts).sum(),
            from_copper: copper.iter().map(|c| c.2).sum(),
            ..Default::default()
        };
        for (f, g) in self.faces.iter().zip(cooling) {
            heat.out[f.way] += g * state.rise[f.value as usize];
        }
        let given = heat.from_parts + heat.from_copper;
        if given > 0.0 {
            heat.imbalance = (heat.out.iter().sum::<f64>() - given).abs() / given;
        }
        for p in &self.parts {
            let rises = p.under.iter().map(|&(i, _)| state.rise[i as usize]);
            heat.parts.push(PartResult {
                part: p.name.clone(),
                at: p.at,
                board: ambient + p.under.iter().map(|&(i, w)| w * state.rise[i as usize]).sum::<f64>(),
                hottest: ambient + rises.fold(f64::MIN, f64::max),
                junction: p.junction.map(|j| ambient + state.rise[j]),
            });
        }

        let sheets: Vec<(&Sheet, usize)> = self.sheets().collect();
        let layers = self.copper.len();
        let conduct = |i: usize| match i.checked_sub(layers) {
            None => COPPER * shape.stack.copper[i].thickness,
            Some(p) => setup.laminate.along * 2.0 * self.planes.all[p].half,
        };
        let seen: Vec<(Vec<f64>, Vec<f64>)> = sheets
            .par_iter()
            .enumerate()
            .map(|(i, &s)| {
                let nodes = s.0.spread_out(self.part_of(s, &state.rise));
                let errors = s.0.roughness(&nodes).into_iter().map(|e| e * conduct(i)).collect();
                (nodes, errors)
            })
            .collect();
        // What the mesh misses, against the heat times the temperature rise it causes.
        let pushed = self.push(setup, copper);
        let work: f64 = pushed.iter().zip(&state.rise).map(|(b, t)| b * t).sum();
        let mut errors: Vec<Vec<f64>> = seen[..layers].iter().map(|s| s.1.clone()).collect();
        let mut laminate = vec![0.0; self.board.0.cells.len()];
        for (_, e) in &seen[layers..] {
            laminate.iter_mut().zip(e).for_each(|(a, b)| *a += b);
        }
        errors.push(laminate);
        if work > 0.0 {
            heat.error = CAUTION * errors.iter().flatten().sum::<f64>() / work;
        }
        let foils = self.copper.iter().map(|s| (&*s.0, FINEST[0]));
        let meshes = foils.chain([(&*self.board.0, FINEST[1])]).zip(&errors);
        let meshes: Vec<_> = meshes.map(|((s, finest), e)| (s, &e[..], finest)).collect();
        let split = worst_squares(&meshes);

        for (l, (s, _)) in self.copper.iter().enumerate() {
            let id = shape.stack.copper[l].id;
            // The board at this depth lies between the planes on either side of it.
            let beside = [self.planes.above[l], self.planes.below[l]].into_iter().flatten();
            let beside: Vec<(f64, &Vec<f64>)> = beside
                .map(|p| (1.0 / self.planes.all[p].half, &seen[layers + p].0))
                .collect();
            let all: f64 = beside.iter().map(|b| b.0).sum();
            let mix = |n: usize| ambient + beside.iter().map(|(w, v)| w * v[n]).sum::<f64>() / all;
            if !beside.is_empty() {
                let nodes = (0..self.board.0.nodes()).map(mix).collect();
                heat.maps.push(Map::new(id, None, self.board.0.clone(), nodes, vec![]));
            }
            let nodes = seen[l].0.iter().map(|v| ambient + v).collect();
            heat.maps.push(Map::new(id, None, s.clone(), nodes, vec![]));
        }
        heat.hottest = self.hottest(&heat.maps);
        (heat, split)
    }

    /// The hottest places, a tenth of the board apart.
    fn hottest(&self, maps: &[Map]) -> Vec<HotPlace> {
        const MOST: usize = 5;
        let mut spots: Vec<HotPlace> = Vec::new();
        for map in maps {
            let mut own: Vec<HotPlace> = map
                .squares()
                .map(|s| HotPlace {
                    at: Point::new((s.min[0] + s.side / 2.0) as i64, (s.min[1] + s.side / 2.0) as i64),
                    layer: map.layer,
                    celsius: s.values.iter().sum::<f64>() / 4.0,
                })
                .collect();
            own.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
            spots.extend(own.into_iter().take(2000));
        }
        spots.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        let mut out: Vec<HotPlace> = Vec::new();
        for s in spots {
            if out.len() < MOST && out.iter().all(|h| h.at.distance(s.at) > self.length * 1e8) {
                out.push(s);
            }
        }
        out
    }
}

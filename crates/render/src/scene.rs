//! Turns a board into lists the graphics card can draw. Slow work, so it belongs on a background thread.

use std::{collections::HashMap, f64::consts::PI, ops::Range, sync::Arc};

use bytemuck::{Pod, Zeroable};
use ecad_model::*;
use rayon::prelude::*;

use crate::{
    geometry::{self, Solid},
    labels::Labels,
    mesh::{self, Local, Mesh, Vertex, local},
    pick::Index,
    text,
};

/// Layers that are not in the file: holes and rings that belong to several at once, and the bare board.
pub const THROUGH: usize = 128;
pub const VIAS: usize = 129;
pub const BOARD: usize = 130;
/// Where lit pads and vias go.
pub const LIT: usize = 131;
pub const LAYERS: usize = 132;

/// Corners that stray less than this are dropped, in nanometres, for each level of detail.
const DETAIL: [f64; 3] = [0.0, 4_000.0, 16_000.0];
pub const LEVELS: usize = DETAIL.len();
/// A level is used once a pixel covers this many times its error, so a change of level cannot be seen.
const HIDDEN: f64 = 3.0;

/// The kinds of thing that have a strength of their own.
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
pub enum Class {
    Track,
    Pad,
    Via,
    Area,
    Graphic,
    Outline,
}

pub const LINE: u32 = 0;
pub const ARC: u32 = 1;
pub const BOX: u32 = 2;
pub const EDGE: u32 = 3;

/// A solid as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Prim {
    /// Start of a line or edge, middle of the rest.
    pub a: Local,
    /// End of a line or edge, half the size of a box, or an arc's radius and middle angle.
    pub b: Local,
    /// Half the width, or the corner radius of a box.
    pub r: f32,
    /// A box's angle, half an arc's angle, or for a line the size of what it is part of:
    /// it fades away once that is too small to read. Zero never fades.
    pub e: f32,
    /// Kind, class, sharp ends and layer.
    pub bits: u32,
    /// Copper layers this is on, for things on several. In lit copper, how far the light travels to each end.
    pub mask: u32,
}

/// A solid in one colour, straight onto the picture. For marks, holes and outlines.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Ink {
    pub prim: Prim,
    /// A place in the shader's palette.
    pub colour: u32,
    /// Pixels to add on every side.
    pub grow: f32,
    /// Pixels wide when only the outline is wanted. Zero fills it.
    pub line: f32,
    /// Pixels in a dash and the gap after it. Zero is solid.
    pub dash: f32,
}

pub fn bits(kind: u32, class: Class, layer: usize) -> u32 {
    kind | (class as u32) << 2 | (layer as u32) << 8
}

impl Prim {
    pub fn layer(&self) -> usize {
        (self.bits >> 8 & 0xff) as usize
    }

    /// Every solid but a polygon, which has to be a mesh.
    pub fn new(solid: &Solid, class: Class, layer: usize, origin: Point) -> Option<Self> {
        let prim = |kind, a, b, r: f64, e: f64| Self {
            a,
            b,
            r: r as f32,
            e: e as f32,
            bits: bits(kind, class, layer),
            mask: u32::MAX,
        };
        Some(match solid {
            Solid::Line { a, b, r } => prim(LINE, local(*a, origin), local(*b, origin), *r, 0.0),
            Solid::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                let mid = (*mid as f32).to_bits() as i32;
                prim(ARC, local(*c, origin), [radius.round() as i32, mid], *r, *half)
            }
            Solid::Box { c, half, r, angle } => {
                let half = [half.0.min(1e9) as i32, half.1.min(1e9) as i32];
                prim(BOX, local(*c, origin), half, *r, angle.to_radians())
            }
            Solid::Poly(_) => return None,
        })
    }

    pub fn edge(e: &mesh::Edge, class: Class, layer: usize) -> Self {
        Self {
            a: e.a,
            b: e.b,
            bits: bits(EDGE, class, layer) | (e.sharp[0] as u32) << 5 | (e.sharp[1] as u32) << 6,
            mask: u32::MAX,
            ..Default::default()
        }
    }

    fn reach(&self) -> [Local; 2] {
        let r = self.r.ceil() as i32;
        let r = match self.bits & 3 {
            BOX => (self.b[0] as f64).hypot(self.b[1] as f64).ceil() as i32,
            ARC => self.b[0].saturating_add(r),
            _ => {
                let lo = [self.a[0].min(self.b[0]) - r, self.a[1].min(self.b[1]) - r];
                return [lo, [self.a[0].max(self.b[0]) + r, self.a[1].max(self.b[1]) + r]];
            }
        };
        [self.a.map(|v| v.saturating_sub(r)), self.a.map(|v| v.saturating_add(r))]
    }
}

/// A run of prims or triangle corners that sit close together, so a frame can skip what is out of view.
#[derive(Clone, Debug)]
pub struct Chunk {
    pub min: Local,
    pub max: Local,
    pub run: Range<u32>,
    /// The largest fading size in it. Zero if anything in it never fades.
    pub size: f32,
}

/// Where each part of a layer is in the lists.
#[derive(Clone, Debug, Default)]
pub struct Part {
    /// Chunks of prims drawn at every level of detail.
    pub plain: Range<usize>,
    /// Chunks of prims for each level: long drawings and the edges of filled shapes.
    pub fine: [Range<usize>; LEVELS],
    /// Chunks of triangles for each level.
    pub mesh: [Range<usize>; LEVELS],
    /// Edges and triangles of filled areas, which are often not shown at all.
    pub areas: [(Range<usize>, Range<usize>); LEVELS],
}

/// The copper of one filled area, so a lit net can be drawn on its own.
#[derive(Clone, Debug)]
pub struct Fill {
    pub net: NetId,
    pub layer: LayerId,
    /// A place in the board's zones, and in that zone's fills.
    pub zone: (u32, u32),
    pub mesh: [Range<u32>; LEVELS],
    pub edges: [Range<u32>; LEVELS],
}

/// Something a net is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Track(u32),
    Via(u32),
    /// A footprint and the pad in it.
    Pad(u32, u32),
    Footprint(u32),
    /// A shape or text of the board itself.
    Shape(u32),
    Text(u32),
    Zone(u32),
    /// A zone inside a footprint.
    PartZone(u32, u32),
    /// A property of a footprint that is drawn, such as its reference.
    Property(u32, u32),
    /// Any other text of a footprint.
    PartText(u32, u32),
}

pub struct Scene {
    pub board: Board,
    /// Everything drawn.
    pub bounds: Rect,
    /// The board's own outline, or everything when it has none.
    pub outline: Rect,
    pub(crate) origin: Point,
    pub(crate) prims: Vec<Prim>,
    pub(crate) chunks: Vec<Chunk>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) mesh_chunks: Vec<Chunk>,
    pub(crate) parts: Vec<Part>,
    pub(crate) fills: Vec<Fill>,
    /// Marks on vias that do not go all the way through, then holes.
    pub(crate) marks: Vec<Ink>,
    /// How many of those are not holes.
    pub(crate) spans: u32,
    pub(crate) mark_chunks: Vec<Chunk>,
    pub(crate) labels: Labels,
    pub(crate) index: Index,
    /// Copper items of each net.
    pub(crate) copper: Vec<Vec<Item>>,
}

struct Poly {
    rings: Vec<Vec<Local>>,
    cut: Vec<Vec<Local>>,
    class: Class,
    layer: usize,
    /// A zone's net, place and fill.
    fill: Option<(NetId, (u32, u32))>,
    mask: u32,
}

/// What one part of the board adds.
#[derive(Default)]
struct Sink {
    origin: Point,
    plain: Vec<Prim>,
    fine: [Vec<Prim>; LEVELS],
    polys: Vec<Poly>,
    marks: Vec<Ink>,
}

pub fn copper_mask(board: &Board, layers: LayerSet) -> u32 {
    board
        .copper()
        .take(32)
        .enumerate()
        .fold(0, |m, (i, l)| m | u32::from(layers.contains(l)) << i)
}

impl Sink {
    fn new(origin: Point) -> Self {
        Self {
            origin,
            ..Default::default()
        }
    }

    fn add(&mut self, solids: &[Solid], class: Class, layer: usize, mask: u32) {
        for s in solids {
            match s {
                Solid::Poly(rings) => self.poly(rings, vec![], class, layer, mask, None),
                s => self
                    .plain
                    .extend(Prim::new(s, class, layer, self.origin).map(|p| Prim { mask, ..p })),
            }
        }
    }

    fn poly(
        &mut self,
        rings: &[Vec<Point>],
        cut: Vec<Vec<Point>>,
        class: Class,
        layer: usize,
        mask: u32,
        fill: Option<(NetId, (u32, u32))>,
    ) {
        let to = |rings: &[Vec<Point>]| {
            rings
                .iter()
                .map(|r| r.iter().map(|&p| local(p, self.origin)).collect())
                .collect()
        };
        self.polys.push(Poly {
            rings: to(rings),
            cut: to(&cut),
            class,
            layer,
            fill,
            mask,
        });
    }

    fn shape(&mut self, s: &Shape, place: &Placement) {
        let mut solids = vec![];
        geometry::shape(s, place, &mut solids);
        let layer = s.layer.0 as usize;
        // Lines wait to be thinned with their neighbours; the rest are as simple as they get.
        for s in &solids {
            match s {
                Solid::Line { .. } => self.fine[0].extend(Prim::new(s, Class::Graphic, layer, self.origin)),
                _ => self.add(std::slice::from_ref(s), Class::Graphic, layer, u32::MAX),
            }
        }
    }

    /// Joins drawn lines that meet end to end and drops corners too small to see.
    fn thin(&mut self) {
        let [all, rest @ ..] = &mut self.fine;
        let mut i = 0;
        while i < all.len() {
            let first = all[i];
            let mut path = vec![first.a, first.b];
            let mut j = i + 1;
            while let Some(p) = all.get(j).filter(|p| p.r == first.r && p.bits == first.bits) {
                let end = path[path.len() - 1];
                if p.a == end {
                    path.push(p.b);
                } else if p.b == end {
                    path.push(p.a);
                } else if j == i + 1 && (p.a == first.a || p.b == first.a) {
                    path.reverse();
                    continue;
                } else {
                    break;
                }
                j += 1;
            }
            for (level, out) in rest.iter_mut().enumerate() {
                let kept = mesh::thin(&path, DETAIL[level + 1]);
                out.extend(kept.windows(2).map(|w| Prim {
                    a: w[0],
                    b: w[1],
                    ..first
                }));
            }
            i = j;
        }
    }

    fn text(&mut self, t: &Text, part: Option<&Footprint>, board: &Board) {
        if !t.visible || !exists(board, t.layer) {
            return;
        }
        let layer = t.layer.0 as usize;
        if let Some(outlines) = &t.outlines {
            for rings in outlines.iter() {
                self.poly(rings, vec![], Class::Graphic, layer, u32::MAX, None);
            }
            return;
        }
        let words = text::resolve(&t.text, t.layer, part, board);
        let r = text::pen(&t.style) as f64 / 2.0;
        let strokes = text::strokes(&words, &t.style);
        let lines = strokes.iter().flat_map(|s| {
            s.windows(2)
                .map(|w| [w[0], w[1]])
                .chain((s.len() == 1).then(|| [s[0], s[0]]))
        });
        let solid = |[a, b]: [[f64; 2]; 2]| Solid::Line {
            a: text::place(t, a),
            b: text::place(t, b),
            r,
        };
        if t.knockout {
            let Some((min, max)) = extent(&strokes) else { return };
            // GetKnockoutTextMargin in KiCad's include/gr_text.h.
            let by = r + r.max((t.style.size.1 as f64 / 9.0).round());
            let frame = [
                [min[0] - by, min[1] - by],
                [max[0] + by, min[1] - by],
                [max[0] + by, max[1] + by],
                [min[0] - by, max[1] + by],
            ];
            // Every stroke has to turn the same way, or two that overlap would cancel out.
            let holes = lines
                .flat_map(|l| solid(l).outline(geometry::TOLERANCE))
                .map(|mut ring| {
                    if turn(&ring) < 0.0 {
                        ring.reverse();
                    }
                    ring
                });
            let frame = frame.map(|p| text::place(t, p)).to_vec();
            self.poly(&[frame], holes.collect(), Class::Graphic, layer, u32::MAX, None);
            return;
        }
        let size = t.style.size.1 as f32;
        for l in lines {
            let prim = Prim::new(&solid(l), Class::Graphic, layer, self.origin);
            self.plain.extend(prim.map(|p| Prim { e: size, ..p }));
        }
    }

    fn pad(&mut self, pad: &Pad, place: &Placement, board: &Board) {
        let mask = copper_mask(board, pad.layers);
        let bare = pad.kind == PadKind::Unplated && pad.drill.is_some_and(|d| d.0 >= pad.size.0 && d.1 >= pad.size.1);
        if mask != 0 && !bare {
            let through = pad.drill.is_some() || mask.count_ones() > 1;
            let layer = if through {
                THROUGH
            } else {
                pad.layers
                    .iter()
                    .find(|&l| is_copper(board, l))
                    .map_or(THROUGH, |l| l.0 as usize)
            };
            self.add(&geometry::pad(pad, place, (0, 0)), Class::Pad, layer, mask);
        }
        for l in pad.layers.iter() {
            let Some(layer) = board.layers.get(l.0 as usize) else {
                continue;
            };
            let grow = match layer.kind {
                LayerKind::Copper(_) => continue,
                LayerKind::Mask => {
                    let m = pad.mask_margin.unwrap_or(board.limits.mask_margin);
                    (m, m)
                }
                LayerKind::Paste => {
                    let m = pad.paste_margin.unwrap_or(board.limits.paste_margin);
                    let ratio = pad.paste_ratio.unwrap_or(board.limits.paste_ratio);
                    let side = |s: Nm| m + (s as f64 * ratio).round() as Nm;
                    (side(pad.size.0), side(pad.size.1))
                }
                _ => (0, 0),
            };
            self.add(&geometry::pad(pad, place, grow), Class::Graphic, l.0 as usize, u32::MAX);
        }
        if let Some(hole) = geometry::pad_hole(pad, place)
            && let Some(prim) = Prim::new(&hole, Class::Pad, THROUGH, self.origin)
        {
            let ink = Ink {
                prim: Prim { mask: u32::MAX, ..prim },
                colour: Palette::Hole as u32,
                ..Default::default()
            };
            self.marks.push(ink);
            if bare {
                self.marks.push(Ink {
                    colour: Palette::Faint as u32,
                    line: 1.0,
                    ..ink
                });
            }
        }
    }

    fn zone(&mut self, z: &Zone, at: (u32, bool), place: &Placement, board: &Board) {
        for (i, f) in z.fills.iter().enumerate().filter(|(_, f)| exists(board, f.layer)) {
            let class = if is_copper(board, f.layer) {
                Class::Area
            } else {
                Class::Graphic
            };
            // A teardrop is part of its track, not an area.
            let class = if z.teardrop { Class::Track } else { class };
            let fill = at.1.then_some((z.net, (at.0, i as u32)));
            self.poly(
                std::slice::from_ref(&f.outline),
                vec![],
                class,
                f.layer.0 as usize,
                u32::MAX,
                fill,
            );
        }
        if z.teardrop {
            return;
        }
        let rings: Polygon = z
            .outline
            .iter()
            .map(|r| r.iter().map(|&p| place.apply(p)).collect())
            .collect();
        let pitch = MM / 2;
        let hatch = if z.keepout.is_some() {
            geometry::hatch_lines(&rings, &[1], pitch)
        } else {
            vec![]
        };
        for l in z.layers.iter() {
            let line = |(a, b), e| {
                Prim::new(&Solid::Line { a, b, r: 0.0 }, Class::Outline, l.0 as usize, self.origin)
                    .map(|p| Prim { e, ..p })
            };
            self.plain.extend(
                rings
                    .iter()
                    .flat_map(|r| geometry::edges(r))
                    .filter_map(|s| line(s, 0.0)),
            );
            self.plain
                .extend(hatch.iter().filter_map(|&s| line(s, pitch as f32 / 2.0)));
        }
    }

    fn via(&mut self, v: &Via, board: &Board) {
        let mask = copper_mask(board, v.pads);
        let r = v.size as f64 / 2.0;
        self.add(&[Solid::disc(v.at, r)], Class::Via, VIAS, mask);
        let hole = v.drill as f64 / 2.0;
        let mut ink = |solid: Solid, colour| {
            let prim = Prim::new(&solid, Class::Via, VIAS, self.origin).map(|p| Prim { mask, ..p });
            self.marks.extend(prim.map(|prim| Ink {
                prim,
                colour,
                ..Default::default()
            }));
        };
        if v.kind != ViaKind::Through {
            // The upper half of the ring takes the colour of its first layer, the lower half that of its last.
            let (mid, wide) = ((r + hole) / 2.0, (r - hole) / 2.0 * 0.6);
            for (layer, up) in [(v.span.0, -1.0), (v.span.1, 1.0)] {
                let arc = Solid::Arc {
                    c: v.at,
                    radius: mid,
                    mid: up * PI / 2.0,
                    half: PI / 2.0 - 0.35,
                    r: wide / 2.0,
                    back: false,
                };
                ink(arc, layer.0 as u32);
            }
        }
        if hole > 0.0 {
            ink(Solid::disc(v.at, hole), Palette::Hole as u32);
        }
    }

    fn part(&mut self, i: u32, f: &Footprint, board: &Board) {
        f.shapes
            .iter()
            .filter(|s| exists(board, s.layer) && !is_edge(board, s.layer))
            .for_each(|s| self.shape(s, &f.place));
        f.pads.iter().for_each(|p| self.pad(p, &f.place, board));
        let text = |t: &Text| Text {
            at: f.place.apply(t.at),
            ..t.clone()
        };
        f.properties
            .iter()
            .filter_map(|p| p.text.as_ref())
            .chain(&f.texts)
            .filter(|t| t.visible)
            .for_each(|t| self.text(&text(t), Some(f), board));
        f.zones.iter().for_each(|z| self.zone(z, (i, false), &f.place, board));
        self.edge(f.shapes.iter(), &f.place, board);
    }

    /// The board's edge is drawn as given, but never thinned or dashed.
    fn edge<'a>(&mut self, shapes: impl Iterator<Item = &'a Shape>, place: &Placement, board: &Board) {
        for s in shapes.filter(|s| is_edge(board, s.layer)) {
            let mut solids = vec![];
            geometry::shape(s, place, &mut solids);
            self.add(&solids, Class::Graphic, s.layer.0 as usize, u32::MAX);
        }
    }
}

/// Colours in the shader's palette, after those of the layers.
#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Palette {
    Hole = LAYERS as u32,
    Faint,
    Ink,
    Ground,
    Gold,
    Error,
    Action,
    ActionFaint,
    OnCopper,
    OnGold,
    Halo,
}
pub const PALETTE: usize = LAYERS + 11;

pub fn is_copper(board: &Board, l: LayerId) -> bool {
    board
        .layers
        .get(l.0 as usize)
        .is_some_and(|l| matches!(l.kind, LayerKind::Copper(_)))
}

/// Whether a layer exists. A damaged file can name one that does not.
fn exists(board: &Board, l: LayerId) -> bool {
    (l.0 as usize) < board.layers.len().min(THROUGH)
}

pub fn is_edge(board: &Board, l: LayerId) -> bool {
    board
        .layers
        .get(l.0 as usize)
        .is_some_and(|l| l.kind == LayerKind::Edge)
}

fn turn(ring: &[Point]) -> f64 {
    let first = ring.first().copied().unwrap_or_default();
    geometry::edges(ring)
        .map(|(a, b)| (a - first, b - first))
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum()
}

pub fn extent(strokes: &[Vec<[f64; 2]>]) -> Option<([f64; 2], [f64; 2])> {
    let mut all = strokes.iter().flatten();
    let first = *all.next()?;
    Some(all.fold((first, first), |(a, b), p| {
        ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])])
    }))
}

/// Joins the loose lines and arcs of the board's edge into closed rings. What does not close is left out.
pub fn edge_rings(board: &Board) -> Polygon {
    let mut left: Vec<Vec<Point>> = vec![];
    let mut take = |s: &Shape, place: &Placement| {
        if !is_edge(board, s.layer) {
            return;
        }
        let bare = Shape {
            width: 0,
            style: LineStyle::Solid,
            fill: ecad_model::Fill::None,
            ..s.clone()
        };
        let mut solids = vec![];
        geometry::shape(&bare, place, &mut solids);
        for s in solids {
            match s {
                Solid::Line { a, b, .. } => left.push(vec![a, b]),
                Solid::Arc {
                    c, radius, mid, half, ..
                } => {
                    let n = ((half * 2.0) / (8.0 * geometry::TOLERANCE as f64 / radius.max(1.0)).sqrt())
                        .ceil()
                        .clamp(2.0, 1e4) as usize;
                    let p = |i: usize| {
                        let a = mid - half + 2.0 * half * i as f64 / n as f64;
                        c + Point::new((radius * a.cos()).round() as Nm, (radius * a.sin()).round() as Nm)
                    };
                    left.push((0..=n).map(p).collect());
                }
                _ => {}
            }
        }
    };
    board.shapes.iter().for_each(|s| take(s, &Placement::default()));
    board
        .footprints
        .iter()
        .for_each(|f| f.shapes.iter().for_each(|s| take(s, &f.place)));

    // Ends within 10 um count as touching, as in KiCad.
    const NEAR: Nm = 10_000;
    let cell = |p: Point| (p.x.div_euclid(NEAR), p.y.div_euclid(NEAR));
    let mut ends: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, path) in left.iter().enumerate() {
        ends.entry(cell(path[0])).or_default().push(i);
        ends.entry(cell(path[path.len() - 1])).or_default().push(i);
    }
    let near = |a: Point, b: Point| a.distance(b) <= NEAR as f64;
    let mut used = vec![false; left.len()];
    let mut rings = vec![];
    for i in 0..left.len() {
        if std::mem::replace(&mut used[i], true) {
            continue;
        }
        let mut ring = left[i].clone();
        loop {
            let end = ring[ring.len() - 1];
            if ring.len() > 2 && near(end, ring[0]) {
                rings.push(ring);
                break;
            }
            let (cx, cy) = cell(end);
            let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (cx + x, cy + y)));
            let next = around
                .filter_map(|c| ends.get(&c))
                .flatten()
                .copied()
                .find(|&j| !used[j] && (near(left[j][0], end) || near(left[j][left[j].len() - 1], end)));
            let Some(j) = next else { break };
            used[j] = true;
            if near(left[j][0], end) {
                ring.extend(&left[j][1..]);
            } else {
                ring.extend(left[j].iter().rev().skip(1));
            }
        }
    }
    rings
}

/// Puts neighbours next to each other: the bits of x and y, interleaved.
fn nearby([x, y]: Local) -> u64 {
    let spread = |v: i32| {
        let mut v = (v as i64 + mesh::REACH) as u64 >> 4;
        for (by, mask) in [
            (16, 0x0000_ffff_0000_ffff),
            (8, 0x00ff_00ff_00ff_00ff),
            (4, 0x0f0f_0f0f_0f0f_0f0f),
            (2, 0x3333_3333_3333_3333),
            (1, 0x5555_5555_5555_5555),
        ] {
            v = (v | v << by) & mask;
        }
        v
    };
    spread(x) | spread(y) << 1
}

fn middle([min, max]: [Local; 2]) -> Local {
    [0, 1].map(|i| ((min[i] as i64 + max[i] as i64) / 2) as i32)
}

fn chunk(
    all: impl Iterator<Item = ([Local; 2], f32)>,
    first: u32,
    size: usize,
    step: u32,
    out: &mut Vec<Chunk>,
) -> Range<usize> {
    let from = out.len();
    for (i, (r, feature)) in all.enumerate() {
        let i = first + i as u32 * step;
        if ((i - first) / step).is_multiple_of(size as u32) {
            out.push(Chunk {
                min: r[0],
                max: r[1],
                run: i..i,
                size: feature,
            });
        }
        if let Some(c) = out.last_mut() {
            c.min = [c.min[0].min(r[0][0]), c.min[1].min(r[0][1])];
            c.max = [c.max[0].max(r[1][0]), c.max[1].max(r[1][1])];
            c.run.end = i + step;
            c.size = if c.size == 0.0 || feature == 0.0 {
                0.0
            } else {
                c.size.max(feature)
            };
        }
    }
    from..out.len()
}

fn fading(p: &Prim) -> f32 {
    if p.bits & 3 == LINE { p.e } else { 0.0 }
}

impl Scene {
    pub fn build(board: &Board) -> Self {
        let rings = edge_rings(board);
        let index = Index::build(board);
        let mut outline = Rect::around(rings.iter().flatten().copied());
        let bounds = index.bounds().union(outline);
        if outline.is_empty() {
            outline = bounds;
        }
        let origin = if bounds.is_empty() {
            Point::ZERO
        } else {
            Point::new(bounds.min.x.midpoint(bounds.max.x), bounds.min.y.midpoint(bounds.max.y))
        };

        let ((mut plain, mut fine, mut marks, mut meshes), labels) = rayon::join(
            || {
                let sinks = Self::sinks(board, origin, &rings);
                Self::merge(sinks)
            },
            || Labels::build(board, &index, origin),
        );

        // Sorting by layer and then place is what lets a frame skip most of the board.
        plain.par_sort_by_cached_key(|p| (p.layer(), fading(p) == 0.0, nearby(middle(p.reach()))));
        fine.par_iter_mut()
            .for_each(|f| f.par_sort_by_cached_key(|p| (p.layer(), fading(p) == 0.0, nearby(middle(p.reach())))));
        marks.par_sort_by_cached_key(|m| (m.colour == Palette::Hole as u32, nearby(m.prim.a)));
        meshes.par_sort_by_cached_key(|(p, _)| {
            (
                p.layer,
                p.class != Class::Area,
                p.rings.first().and_then(|r| r.first()).map_or(0, |&c| nearby(c)),
            )
        });

        let mut s = Self {
            board: board.clone(),
            bounds,
            outline,
            origin,
            prims: plain,
            chunks: vec![],
            vertices: vec![],
            indices: vec![],
            mesh_chunks: vec![],
            parts: vec![Part::default(); LAYERS],
            fills: vec![],
            spans: marks.partition_point(|m| m.colour != Palette::Hole as u32) as u32,
            marks,
            mark_chunks: vec![],
            labels,
            index,
            copper: copper(board),
        };
        let mut chunks = vec![];
        for run in s.prims.chunk_by(|a, b| a.layer() == b.layer()) {
            let first = (run.as_ptr() as usize - s.prims.as_ptr() as usize) / size_of::<Prim>();
            s.parts[run[0].layer()].plain = chunk(
                run.iter().map(|p| (p.reach(), fading(p))),
                first as u32,
                512,
                1,
                &mut chunks,
            );
        }
        for m in &meshes {
            if let Some((net, zone)) = m.0.fill {
                s.fills.push(Fill {
                    net,
                    layer: LayerId(m.0.layer as u8),
                    zone,
                    mesh: Default::default(),
                    edges: Default::default(),
                });
            }
        }
        for level in 0..LEVELS {
            let mut fill = 0;
            let mut lines = fine[level].as_slice();
            for layer in 0..LAYERS {
                for areas in [true, false] {
                    let (first_prim, first_index) = (s.prims.len(), s.indices.len());
                    let mine = |p: &Poly| p.layer == layer && (p.class == Class::Area) == areas;
                    for (poly, mesh) in meshes.iter_mut().filter(|m| mine(&m.0)) {
                        let mesh = std::mem::take(&mut mesh[level]);
                        let (p, i, v) = (s.prims.len() as u32, s.indices.len() as u32, s.vertices.len() as u32);
                        s.prims.extend(mesh.edges.iter().map(|e| Prim {
                            mask: poly.mask,
                            ..Prim::edge(e, poly.class, poly.layer)
                        }));
                        s.indices.extend(mesh.indices.iter().map(|i| i + v));
                        s.vertices.extend(mesh.vertices);
                        if poly.fill.is_some() {
                            s.fills[fill].mesh[level] = i..s.indices.len() as u32;
                            s.fills[fill].edges[level] = p..s.prims.len() as u32;
                            fill += 1;
                        }
                    }
                    if !areas {
                        let n = lines.partition_point(|p| p.layer() == layer);
                        s.prims.extend(&lines[..n]);
                        lines = &lines[n..];
                    }
                    let edges = chunk(
                        s.prims[first_prim..].iter().map(|p| (p.reach(), fading(p))),
                        first_prim as u32,
                        512,
                        1,
                        &mut chunks,
                    );
                    let reach = |t: &[u32; 3]| {
                        let p = [0, 1, 2].map(|i| s.vertices[t[i] as usize].at);
                        let pick = |f: fn(i32, i32) -> i32| [0, 1].map(|k| f(f(p[0][k], p[1][k]), p[2][k]));
                        ([pick(i32::min), pick(i32::max)], 0.0)
                    };
                    let mesh = chunk(
                        s.indices[first_index..].as_chunks::<3>().0.iter().map(reach),
                        first_index as u32,
                        1024,
                        3,
                        &mut s.mesh_chunks,
                    );
                    let part = &mut s.parts[layer];
                    if areas {
                        part.areas[level] = (edges, mesh);
                    } else {
                        (part.fine[level], part.mesh[level]) = (edges, mesh);
                    }
                }
            }
        }
        chunk(
            s.marks.iter().map(|m| (m.prim.reach(), 0.0)),
            0,
            512,
            1,
            &mut s.mark_chunks,
        );
        s.chunks = chunks;
        s
    }

    fn sinks(board: &Board, origin: Point, rings: &Polygon) -> Vec<Sink> {
        let new = || Sink::new(origin);
        let here = Placement::default();
        let mut first = new();
        for t in board.tracks.iter().filter(|t| exists(board, t.layer)) {
            first.add(&geometry::track(t), Class::Track, t.layer.0 as usize, u32::MAX);
        }
        board.vias.iter().for_each(|v| first.via(v, board));
        board
            .zones
            .iter()
            .enumerate()
            .for_each(|(i, z)| first.zone(z, (i as u32, true), &here, board));
        board
            .shapes
            .iter()
            .filter(|s| exists(board, s.layer) && !is_edge(board, s.layer))
            .for_each(|s| first.shape(s, &here));
        first.edge(board.shapes.iter(), &here, board);
        board.texts.iter().for_each(|t| first.text(t, None, board));
        if !rings.is_empty() {
            first.poly(rings, vec![], Class::Graphic, BOARD, u32::MAX, None);
        }
        first.thin();
        let parts: Vec<(usize, &Arc<Footprint>)> = board.footprints.iter().enumerate().collect();
        let mut sinks: Vec<Sink> = parts
            .par_iter()
            .map(|(i, f)| {
                let mut s = new();
                s.part(*i as u32, f, board);
                s.thin();
                s
            })
            .collect();
        sinks.push(first);
        sinks
    }

    #[allow(clippy::type_complexity)]
    fn merge(sinks: Vec<Sink>) -> (Vec<Prim>, [Vec<Prim>; LEVELS], Vec<Ink>, Vec<(Poly, Vec<Mesh>)>) {
        let mut out = (vec![], [const { vec![] }; LEVELS], vec![], vec![]);
        for s in sinks {
            out.0.extend(s.plain);
            out.1.iter_mut().zip(s.fine).for_each(|(a, b)| a.extend(b));
            out.2.extend(s.marks);
            out.3.extend(s.polys);
        }
        let build = |p: Poly| {
            let mesh = mesh::fill(&p.rings, &p.cut, bits(0, p.class, p.layer), &DETAIL);
            (p, mesh)
        };
        let meshes = out.3.into_par_iter().with_max_len(1).map(build).collect();
        (out.0, out.1, out.2, meshes)
    }

    /// Which level of detail suits a scale in pixels per nanometre.
    pub(crate) fn level(scale: f64) -> usize {
        DETAIL.iter().rposition(|d| d * HIDDEN * scale <= 1.0).unwrap_or(0)
    }

    /// Bytes this scene takes on the graphics card.
    pub fn gpu_bytes(&self) -> usize {
        size_of_val(&*self.prims)
            + size_of_val(&*self.vertices)
            + size_of_val(&*self.indices)
            + size_of_val(&*self.marks)
    }

    /// How many shapes and triangles it holds, at full detail.
    pub fn counts(&self) -> (usize, usize) {
        let of = |chunks: &[Chunk], r: &Range<usize>| chunks[r.clone()].iter().map(|c| c.run.len()).sum::<usize>();
        let shapes = self
            .parts
            .iter()
            .map(|p| of(&self.chunks, &p.plain) + of(&self.chunks, &p.fine[0]) + of(&self.chunks, &p.areas[0].0))
            .sum();
        (
            shapes,
            self.parts
                .iter()
                .map(|p| of(&self.mesh_chunks, &p.mesh[0]) + of(&self.mesh_chunks, &p.areas[0].1))
                .sum::<usize>()
                / 3,
        )
    }
}

fn copper(board: &Board) -> Vec<Vec<Item>> {
    let mut nets = vec![vec![]; board.nets.len()];
    let mut add = |net: NetId, item| {
        if net != NetId::NONE
            && let Some(n) = nets.get_mut(net.0 as usize)
        {
            n.push(item);
        }
    };
    board
        .tracks
        .iter()
        .enumerate()
        .for_each(|(i, t)| add(t.net, Item::Track(i as u32)));
    board
        .vias
        .iter()
        .enumerate()
        .for_each(|(i, v)| add(v.net, Item::Via(i as u32)));
    for (i, f) in board.footprints.iter().enumerate() {
        f.pads
            .iter()
            .enumerate()
            .for_each(|(k, p)| add(p.net, Item::Pad(i as u32, k as u32)));
    }
    nets
}

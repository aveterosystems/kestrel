//! A mesh of squares that fits itself to the copper.
//!
//! Each square holds the exact share of copper inside it, so a straight track is solved exactly at
//! any angle and any square size (the finite cell method: Parvizian, Düster and Rank, 2007).
//! Squares split until each holds at most one edge of copper, then wherever the error is largest.
//! Two pieces of copper in one square are kept apart, so a gap never carries current.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use ecad_model::Point;
use i_overlay::core::fill_rule::FillRule;
use rayon::prelude::*;

use crate::copper::{self, Outlines};

/// The deepest split. A 2 m root square then has squares of 2 µm.
const DEPTH: u8 = 20;

pub(crate) type Xy = [f64; 2];

/// Splits the bits of `v` apart, for a code that keeps neighbours close together in memory.
fn spread(v: u32) -> u64 {
    let mut v = v as u64;
    v = (v | v << 16) & 0x0000_FFFF_0000_FFFF;
    v = (v | v << 8) & 0x00FF_00FF_00FF_00FF;
    v = (v | v << 4) & 0x0F0F_0F0F_0F0F_0F0F;
    v = (v | v << 2) & 0x3333_3333_3333_3333;
    (v | v << 1) & 0x5555_5555_5555_5555
}

/// A square's place: its level and its column and row at that level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub level: u8,
    pub x: u32,
    pub y: u32,
}

impl Key {
    pub(crate) const ROOT: Self = Self { level: 0, x: 0, y: 0 };

    /// The first smallest square inside this one, along the curve that orders all squares.
    fn code(self) -> u64 {
        (spread(self.x) | spread(self.y) << 1) << (2 * (DEPTH - self.level))
    }

    /// Marks a square to be split, and with it every larger square around it.
    pub(crate) fn mark(self, marks: &mut HashSet<Key>) {
        let mut key = self;
        while marks.insert(key) && key.level > 0 {
            key = key.parent();
        }
    }

    /// Marks a square to be split `times` over.
    pub(crate) fn mark_deep(self, times: u32, marks: &mut HashSet<Key>) {
        if times > 0 {
            marks.insert(self);
            (0..4).for_each(|i| self.child(i).mark_deep(times - 1, marks));
        }
    }

    fn parent(self) -> Self {
        Self {
            level: self.level - 1,
            x: self.x / 2,
            y: self.y / 2,
        }
    }

    pub(crate) fn child(self, i: u32) -> Self {
        Self {
            level: self.level + 1,
            x: self.x * 2 + (i & 1),
            y: self.y * 2 + (i >> 1),
        }
    }

    /// Next door: 0 left, 1 right, 2 up, 3 down.
    fn beside(self, side: usize) -> Option<Self> {
        let (dx, dy) = [(-1, 0), (1, 0), (0, -1), (0, 1)][side];
        let end = 1i64 << self.level;
        let (x, y) = (self.x as i64 + dx, self.y as i64 + dy);
        ((0..end).contains(&x) && (0..end).contains(&y)).then_some(Self {
            level: self.level,
            x: x as u32,
            y: y as u32,
        })
    }
}

#[derive(Default)]
pub(crate) struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_u64(b as u64));
    }
    fn write_u64(&mut self, v: u64) {
        let h = (self.0 ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ h >> 32;
    }
}

type Codes<T> = HashMap<u64, T, BuildHasherDefault<Mix>>;

/// Closed outlines clipped to one square.
#[derive(Clone, Debug, Default)]
pub(crate) struct Clip {
    points: Vec<Xy>,
    ends: Vec<u32>,
}

impl Clip {
    pub(crate) fn new(rings: &[Vec<Point>]) -> Self {
        let mut out = Self::default();
        for ring in rings {
            out.points.extend(ring.iter().map(|p| [p.x as f64, p.y as f64]));
            out.ends.push(out.points.len() as u32);
        }
        out
    }

    fn rings(&self) -> impl Iterator<Item = &[Xy]> {
        let mut from = 0;
        self.ends.iter().map(move |&end| {
            let ring = &self.points[from..end as usize];
            from = end as usize;
            ring
        })
    }

    fn edges(&self) -> impl Iterator<Item = (Xy, Xy)> {
        self.rings()
            .flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
    }

    /// What lies on one side of an upright or level line. Clipped edges run along the line.
    fn half(&self, axis: usize, line: f64, above: bool) -> Self {
        let inside = |p: Xy| if above { p[axis] >= line } else { p[axis] <= line };
        let mut out = Self::default();
        for ring in self.rings() {
            let start = out.points.len();
            let mut put = |p: Xy| {
                // Back and forth along the line adds nothing, so only the ends of a run are kept.
                if let [.., a, b] = out.points[start..]
                    && a[axis] == line
                    && b[axis] == line
                    && p[axis] == line
                {
                    out.points.pop();
                }
                if out.points[start..].last() != Some(&p) {
                    out.points.push(p);
                }
            };
            let Some(&last) = ring.last() else { continue };
            let mut from = last;
            for &to in ring {
                if inside(from) != inside(to) {
                    let t = (line - from[axis]) / (to[axis] - from[axis]);
                    let mut cross = [0.0; 2];
                    cross[axis] = line;
                    cross[1 - axis] = from[1 - axis] + t * (to[1 - axis] - from[1 - axis]);
                    put(cross);
                }
                if inside(to) {
                    put(to);
                }
                from = to;
            }
            if out.points.len() - start < 3 {
                out.points.truncate(start);
            } else {
                out.ends.push(out.points.len() as u32);
            }
        }
        out
    }

    pub(crate) fn quarters(&self, mid: Xy) -> [Self; 4] {
        let (left, right) = (self.half(0, mid[0], false), self.half(0, mid[0], true));
        [
            left.half(1, mid[1], false),
            right.half(1, mid[1], false),
            left.half(1, mid[1], true),
            right.half(1, mid[1], true),
        ]
    }

    pub(crate) fn contains(&self, p: Xy) -> bool {
        let mut turns = 0;
        for (a, b) in self.edges() {
            let side = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
            if a[1] <= p[1] && b[1] > p[1] && side > 0.0 {
                turns += 1;
            } else if a[1] > p[1] && b[1] <= p[1] && side < 0.0 {
                turns -= 1;
            }
        }
        turns != 0
    }
}

/// Integrals over the copper in a square, in units of the square: 1, x, y, x², y².
pub(crate) type Moments = [f64; 5];

pub(crate) const FULL: Moments = [1.0, 0.5, 0.5, 1.0 / 3.0, 1.0 / 3.0];

/// Points and weights that integrate anything up to the fourth power exactly over the copper in a
/// square, in units of the square. Triangles from the middle to each edge add up, signs and all.
pub(crate) fn quadrature(clip: &Clip, square: Square) -> Vec<(Xy, f64)> {
    const A: (f64, f64) = (0.445_948_490_915_965, 0.223_381_589_678_011);
    const B: (f64, f64) = (0.091_576_213_509_771, 0.109_951_743_655_322);
    let mut out = Vec::new();
    let turn = signed_area(clip, square).signum();
    for (p, q) in clip.edges() {
        let (p, q) = (square.local(p), square.local(q));
        let area = turn * ((p[0] - 0.5) * (q[1] - 0.5) - (q[0] - 0.5) * (p[1] - 0.5)) / 2.0;
        if area == 0.0 {
            continue;
        }
        for (a, w) in [A, B] {
            let c = 1.0 - 2.0 * a;
            for [u, v, k] in [[a, a, c], [a, c, a], [c, a, a]] {
                out.push(([u * 0.5 + v * p[0] + k * q[0], u * 0.5 + v * p[1] + k * q[1]], area * w));
            }
        }
    }
    out
}

/// The same for a square that may be covered whole.
pub(crate) fn quadrature_or_full(clip: Option<&Clip>, square: Square) -> Vec<(Xy, f64)> {
    let near = (1.0 - 1.0 / 3.0f64.sqrt()) / 2.0;
    let ends = [near, 1.0 - near];
    let full = || ends.iter().flat_map(|&x| ends.map(|y| ([x, y], 0.25))).collect();
    clip.map_or_else(full, |c| quadrature(c, square))
}

fn signed_area(clip: &Clip, square: Square) -> f64 {
    let cross = |(p, q): (Xy, Xy)| {
        let (p, q) = (square.local(p), square.local(q));
        (p[0] - 0.5) * (q[1] - 0.5) - (q[0] - 0.5) * (p[1] - 0.5)
    };
    clip.edges().map(cross).sum::<f64>() / 2.0
}

fn moments(clip: &Clip, square: Square) -> Moments {
    let mut m = [0.0; 5];
    for (p, q) in clip.edges() {
        // Relative to the middle, where cancelling is mildest.
        let (p, q) = (square.local(p), square.local(q));
        let (px, py, qx, qy) = (p[0] - 0.5, p[1] - 0.5, q[0] - 0.5, q[1] - 0.5);
        let cross = px * qy - qx * py;
        m[0] += cross / 2.0;
        m[1] += cross * (px + qx) / 6.0;
        m[2] += cross * (py + qy) / 6.0;
        m[3] += cross * (px * px + px * qx + qx * qx) / 12.0;
        m[4] += cross * (py * py + py * qy + qy * qy) / 12.0;
    }
    if m[0] < 0.0 {
        m.iter_mut().for_each(|v| *v = -*v);
    }
    let [a, x, y, xx, yy] = m;
    [a, x + a / 2.0, y + a / 2.0, xx + x + a / 4.0, yy + y + a / 4.0]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Square {
    pub min: Xy,
    pub side: f64,
}

impl Square {
    pub(crate) fn local(&self, p: Xy) -> Xy {
        [(p[0] - self.min[0]) / self.side, (p[1] - self.min[1]) / self.side]
    }

    /// Corners in the order of [`corner_weights`].
    pub(crate) fn corner(&self, i: usize) -> Xy {
        [
            self.min[0] + (i & 1) as f64 * self.side,
            self.min[1] + (i >> 1) as f64 * self.side,
        ]
    }

    pub(crate) fn mid(&self) -> Xy {
        self.min.map(|v| v + self.side / 2.0)
    }
}

/// The four corner weights at a place inside a square: top left, top right, bottom left, bottom right.
pub(crate) fn corner_weights([x, y]: Xy) -> [f64; 4] {
    [(1.0 - x) * (1.0 - y), x * (1.0 - y), (1.0 - x) * y, x * y]
}

/// The slope of a value given at the four corners, per side length.
pub(crate) fn slope(v: [f64; 4], [x, y]: Xy) -> Xy {
    [
        (v[1] - v[0]) * (1.0 - y) + (v[3] - v[2]) * y,
        (v[2] - v[0]) * (1.0 - x) + (v[3] - v[1]) * x,
    ]
}

/// A square's conductance matrix for a sheet of one siemens per square.
pub(crate) fn stiffness(m: &Moments) -> [[f64; 4]; 4] {
    let [one, x, y, xx, yy] = *m;
    let (a, b, c) = (one - 2.0 * y + yy, y - yy, yy);
    let (d, e, f) = (one - 2.0 * x + xx, x - xx, xx);
    [
        [a + d, e - a, b - d, -b - e],
        [e - a, a + f, -b - e, b - f],
        [b - d, -b - e, c + d, e - c],
        [-b - e, b - f, e - c, c + f],
    ]
}

/// One piece of copper in one square.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub key: Key,
    pub moments: Moments,
    /// The corners' places in [`Sheet::ties`].
    pub nodes: [u32; 4],
    /// Its outline, when copper does not fill the square.
    pub clip: Option<Box<Clip>>,
}

impl Cell {
    /// Whether a place, in units of the square, is on this piece of copper.
    pub(crate) fn holds(&self, square: Square, [x, y]: Xy) -> bool {
        let p = [square.min[0] + x * square.side, square.min[1] + y * square.side];
        self.clip.as_ref().is_none_or(|c| c.contains(p))
    }
}

/// A place that wants small squares: a box, and the largest square allowed in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hint {
    pub min: Xy,
    pub max: Xy,
    pub side: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    /// Largest square anywhere, in nanometres.
    pub largest: f64,
    /// Squares are not split below this just to follow the outline.
    pub smallest: f64,
}

impl Sizes {
    pub(crate) fn times(self, by: f64) -> Self {
        Self {
            largest: self.largest * by,
            smallest: self.smallest * by,
        }
    }
}

/// The error measured from slopes comes out a little below half the true one at worst, on the exact
/// cases.
pub(crate) const CAUTION: f64 = 2.5;

/// The mesh of one net on one layer.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    root: Option<Square>,
    /// In the order of [`Key::code`]. Two pieces in the same square sit next to each other.
    pub cells: Vec<Cell>,
    codes: Vec<u64>,
    /// How many free values it has.
    pub free: usize,
    /// For each corner, where its span of `parts` starts.
    starts: Vec<u32>,
    /// The free values a corner follows and by how much. Most follow one, wholly.
    parts: Vec<(u32, f64)>,
}

struct Leaf {
    key: Key,
    clip: Option<Clip>,
}

struct Builder<'a> {
    root: Square,
    sizes: Sizes,
    split: &'a HashSet<Key>,
}

/// How a square's outline looks from inside it.
enum Look {
    Empty,
    Full,
    /// At most one edge of copper passes through.
    Simple,
    /// More than one edge, or an edge that closes on itself.
    Busy,
}

fn look(clip: &Clip, s: Square) -> Look {
    let (lo, hi) = (s.min, [s.min[0] + s.side, s.min[1] + s.side]);
    let on_side = |a: Xy, b: Xy| (0..2).any(|k| a[k] == b[k] && (a[k] == lo[k] || a[k] == hi[k]));
    let (mut chains, mut closed) = (0, false);
    for ring in clip.rings() {
        let n = ring.len();
        let real = |i: usize| !on_side(ring[i % n], ring[(i + 1) % n]);
        let starts = (0..n).filter(|&i| real(i + 1) && !real(i)).count();
        chains += starts;
        closed |= starts == 0 && real(0);
    }
    if closed || chains > 1 {
        Look::Busy
    } else if chains == 1 {
        Look::Simple
    } else if signed_area(clip, s).abs() > 0.5 {
        Look::Full
    } else {
        Look::Empty
    }
}

impl Builder<'_> {
    fn square(&self, key: Key) -> Square {
        square(self.root, key)
    }

    fn wants_split(&self, key: Key, s: Square, hints: &[Hint], look: &Look) -> bool {
        key.level < DEPTH
            && (s.side > self.sizes.largest
                || self.split.contains(&key)
                || matches!(look, Look::Busy) && s.side >= 2.0 * self.sizes.smallest
                || hints.iter().any(|h| s.side > h.side))
    }

    fn grow(&self, key: Key, clip: Option<Clip>, hints: &[Hint]) -> Vec<Leaf> {
        let s = self.square(key);
        let seen = clip.as_ref().map_or(Look::Full, |c| look(c, s));
        let clip = match seen {
            Look::Empty => return vec![],
            Look::Full => None,
            _ => clip,
        };
        let touches = |h: &&Hint| (0..2).all(|k| h.min[k] < s.min[k] + s.side && h.max[k] > s.min[k]);
        let hints: Vec<Hint> = hints.iter().filter(touches).copied().collect();
        if !self.wants_split(key, s, &hints, &seen) {
            return vec![Leaf { key, clip }];
        }
        let big = hints.len() > 200 || clip.as_ref().is_some_and(|c| c.points.len() > 2000);
        let [a, b, c, d] = quarters(clip, s);
        let grow = |i, clip: Option<Option<Clip>>| clip.map_or(vec![], |c| self.grow(key.child(i), c, &hints));
        let mut out;
        if big {
            let ((a, b), (c, d)) = rayon::join(
                || rayon::join(|| grow(0, a), || grow(1, b)),
                || rayon::join(|| grow(2, c), || grow(3, d)),
            );
            out = a;
            out.extend(b);
            out.extend(c);
            out.extend(d);
        } else {
            out = grow(0, a);
            out.extend(grow(1, b));
            out.extend(grow(2, c));
            out.extend(grow(3, d));
        }
        out
    }

    /// Splits squares until no side is shared with one more than twice as large.
    fn balance(&self, leaves: Vec<Leaf>) -> Vec<Leaf> {
        let mut todo: Vec<Key> = leaves.iter().map(|l| l.key).collect();
        let mut all: Codes<Leaf> = leaves.into_iter().map(|l| (l.key.code(), l)).collect();
        while let Some(key) = todo.pop() {
            if key.level < 2 || all.get(&key.code()).is_none_or(|l| l.key != key) {
                continue;
            }
            for next in (0..4).filter_map(|side| key.beside(side)) {
                // A square and the first of its quarters share a code, so the level tells them apart.
                let mut look_at = next;
                let up = loop {
                    match all.get(&look_at.code()) {
                        Some(l) if l.key.level <= look_at.level => break Some(l.key),
                        _ if look_at.level == 0 => break None,
                        _ => look_at = look_at.parent(),
                    }
                };
                let Some(up) = up.filter(|up| up.level + 1 < key.level) else {
                    continue;
                };
                let Some(leaf) = all.remove(&up.code()) else { continue };
                for (i, clip) in quarters(leaf.clip, self.square(up)).into_iter().enumerate() {
                    let key = up.child(i as u32);
                    let Some(clip) = clip else { continue };
                    let clip = match clip.as_ref().map_or(Look::Full, |c| look(c, self.square(key))) {
                        Look::Empty => continue,
                        Look::Full => None,
                        _ => clip,
                    };
                    all.insert(key.code(), Leaf { key, clip });
                    todo.push(key);
                }
                // The new squares may still be too large next to this one.
                todo.push(key);
            }
        }
        let mut leaves: Vec<Leaf> = all.into_values().collect();
        leaves.sort_unstable_by_key(|l| l.key.code());
        leaves
    }
}

fn square(root: Square, key: Key) -> Square {
    let side = root.side / (1u64 << key.level) as f64;
    Square {
        min: [root.min[0] + key.x as f64 * side, root.min[1] + key.y as f64 * side],
        side,
    }
}

/// The four quarters of a square's copper. The outer `None` is a quarter without any.
fn quarters(clip: Option<Clip>, s: Square) -> [Option<Option<Clip>>; 4] {
    match clip {
        None => [const { Some(None) }; 4],
        Some(c) => c.quarters(s.mid()).map(|q| (!q.points.is_empty()).then_some(Some(q))),
    }
}

/// Where copper meets each side of a square: 0 left, 1 right, 2 top, 3 bottom. Places along the
/// side are in units of the square.
type Openings = [Vec<(f64, f64)>; 4];

fn openings(clip: Option<&Clip>, s: Square) -> Openings {
    let Some(clip) = clip else {
        return std::array::from_fn(|_| vec![(0.0, 1.0)]);
    };
    let mut runs: [Vec<(f64, i32)>; 4] = Default::default();
    let hi = [s.min[0] + s.side, s.min[1] + s.side];
    for (a, b) in clip.edges() {
        for axis in 0..2 {
            for (end, line) in [s.min[axis], hi[axis]].into_iter().enumerate() {
                if a[axis] == line && b[axis] == line {
                    let along = |p: Xy| s.local(p)[1 - axis];
                    runs[axis * 2 + end].extend([(along(a), 1), (along(b), -1)]);
                }
            }
        }
    }
    runs.map(|mut run| {
        run.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let (mut out, mut depth, mut from) = (Vec::new(), 0, 0.0);
        for (t, d) in run {
            if depth == 0 {
                from = t;
            }
            depth += d;
            if depth == 0 && t - from > 1e-9 {
                out.push((from, t));
            }
        }
        out
    })
}

/// Splits a square's copper into the pieces that do not touch inside it.
fn pieces(clip: Clip, s: Square) -> Vec<Clip> {
    // Whole numbers fine enough that rounding is far below any real dimension.
    let grid = (1u64 << 40) as f64;
    let to = |p: &Xy| {
        let l = s.local(*p);
        Point::new((l[0] * grid).round() as i64, (l[1] * grid).round() as i64)
    };
    let hi = [s.min[0] + s.side, s.min[1] + s.side];
    let back = |p: Point| {
        let one = |v: i64, k: usize| match v {
            0 => s.min[k],
            v if v == grid as i64 => hi[k],
            v => s.min[k] + v as f64 / grid * s.side,
        };
        [one(p.x, 0), one(p.y, 1)]
    };
    let rings: Outlines = clip.rings().map(|r| r.iter().map(to).collect()).collect();
    let joined = copper::pieces(&rings, FillRule::NonZero);
    let one = |piece: Outlines| {
        let mut out = Clip::default();
        for ring in piece {
            out.points.extend(ring.into_iter().map(back));
            out.ends.push(out.points.len() as u32);
        }
        out
    };
    if joined.is_empty() {
        vec![clip]
    } else {
        joined.into_iter().map(one).collect()
    }
}

/// Where a corner's value comes from.
#[derive(Clone, Copy)]
enum Rule {
    /// It is one of the unknowns.
    Free,
    /// Halfway between two others.
    Between(u32, u32),
    /// Carried on from the four corners of another square.
    Beyond([u32; 4], [f64; 4]),
}

struct Sets(Vec<u32>);

impl Sets {
    fn find(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            self.0[i as usize] = self.0[self.0[i as usize] as usize];
            i = self.0[i as usize];
        }
        i
    }
    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

/// The two corners on each side: left, right, top, bottom.
const SIDE: [[usize; 2]; 4] = [[0, 2], [1, 3], [0, 1], [2, 3]];

impl Sheet {
    pub(crate) fn new(rings: &[Vec<Point>], sizes: Sizes, hints: &[Hint], split: &HashSet<Key>) -> Self {
        let clip = Clip::new(rings);
        if clip.points.is_empty() {
            return Self::default();
        }
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &clip.points {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        // Powers of two of the largest square, so that a finer mesh splits a coarser one exactly.
        let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0);
        // Whole nanometres, so that every corner of every square is an exact number and the same
        // line has the same place from both sides.
        let mut side = sizes.largest.round().max(1.0);
        while side < extent * 1.01 {
            side *= 2.0;
        }
        // Off centre by an odd share, so that board grids seldom run along the sides of squares.
        let slack = |k: usize| (lo[k] - (side - (hi[k] - lo[k])) * 0.381_966).round();
        let root = Square {
            min: [slack(0), slack(1)],
            side,
        };
        let build = Builder { root, sizes, split };
        let leaves = build.balance(build.grow(Key::ROOT, Some(clip), hints));

        let mut sheet = Self {
            root: Some(root),
            ..Default::default()
        };
        let mut open: Vec<Openings> = Vec::with_capacity(leaves.len());
        for leaf in leaves {
            let s = square(root, leaf.key);
            let busy = leaf.clip.as_ref().is_some_and(|c| matches!(look(c, s), Look::Busy));
            let parts: Vec<Option<Clip>> = match leaf.clip {
                Some(c) if busy => pieces(c, s).into_iter().map(Some).collect(),
                c => vec![c],
            };
            for clip in parts {
                let m = clip.as_ref().map_or(FULL, |c| moments(c, s));
                // Specks far below any real copper would only spoil the arithmetic.
                if m[0] < 1e-9 {
                    continue;
                }
                open.push(openings(clip.as_ref(), s));
                sheet.codes.push(leaf.key.code());
                sheet.cells.push(Cell {
                    key: leaf.key,
                    moments: m,
                    nodes: [0; 4],
                    clip: clip.map(Box::new),
                });
            }
        }
        sheet.connect(&open);
        sheet
    }

    /// Gives neighbouring corners the same value wherever copper crosses the side between them.
    fn connect(&mut self, open: &[Openings]) {
        let mut first: Codes<u32> = Codes::default();
        for (i, &code) in self.codes.iter().enumerate() {
            first.entry(code).or_insert(i as u32);
        }
        let mut sets = Sets((0..self.cells.len() as u32 * 4).collect());
        let mut follows: Vec<(u32, u32, u32)> = Vec::new();
        let mut links: Vec<(u32, u32)> = Vec::new();
        for (i, cell) in self.cells.iter().enumerate() {
            for side in 0..4 {
                if open[i][side].is_empty() {
                    continue;
                }
                let Some(next) = cell.key.beside(side) else { continue };
                let same = first.get(&next.code()).filter(|&&j| self.cells[j as usize].key == next);
                let larger = (next.level > 0).then(|| next.parent());
                let larger = larger.and_then(|p| first.get(&p.code()).filter(|&&j| self.cells[j as usize].key == p));
                // Two of one size meet twice; once is enough.
                let (start, coarse) = match (same, larger) {
                    (Some(&j), _) if side % 2 == 1 => (j, false),
                    (None, Some(&j)) => (j, true),
                    _ => continue,
                };
                let half = (if side < 2 { cell.key.y } else { cell.key.x } & 1) as f64;
                let onto = |t: f64| if coarse { (t + half) / 2.0 } else { t };
                let code = self.codes[start as usize];
                for j in (start..).take_while(|&j| self.codes.get(j as usize) == Some(&code)) {
                    let theirs = &open[j as usize][side ^ 1];
                    let meets =
                        |&(a, b): &(f64, f64)| theirs.iter().any(|&(c, d)| onto(b).min(d) - onto(a).max(c) > 1e-9);
                    if !open[i][side].iter().any(meets) {
                        continue;
                    }
                    links.push((i as u32, j));
                    let mine = SIDE[side].map(|c| i as u32 * 4 + c as u32);
                    let ends = SIDE[side ^ 1].map(|c| j * 4 + c as u32);
                    if coarse {
                        // One corner is shared and the other is halfway along the larger side.
                        let half = half as usize;
                        sets.join(mine[half], ends[half]);
                        follows.push((mine[1 - half], ends[0], ends[1]));
                    } else {
                        sets.join(mine[0], ends[0]);
                        sets.join(mine[1], ends[1]);
                    }
                }
            }
        }
        let slots = sets.0.len();
        let mut rules = vec![Rule::Free; slots];
        for (slot, a, b) in follows {
            let (slot, a, b) = (sets.find(slot), sets.find(a), sets.find(b));
            if slot != a && slot != b {
                rules[slot as usize] = Rule::Between(a, b);
            }
        }
        self.steady(&mut sets, &links, &mut rules);
        let mut number = vec![u32::MAX; slots];
        let mut free = vec![u32::MAX; slots];
        self.starts.push(0);
        for slot in 0..slots as u32 {
            let set = sets.find(slot);
            if number[set as usize] == u32::MAX {
                number[set as usize] = self.starts.len() as u32 - 1;
                let start = self.parts.len();
                self.follow(set, 1.0, &rules, &mut free, 0);
                self.merge_parts(start);
                self.starts.push(self.parts.len() as u32);
            }
            self.cells[slot as usize / 4].nodes[slot as usize % 4] = number[set as usize];
        }
    }

    /// A corner that only touches slivers of copper is hardly held by anything, which would make
    /// the equations very slow to settle. Such corners take the value that the nearest well-filled
    /// square gives when its slope is carried on (Badia, Verdugo and Martín, 2018). An even slope
    /// stays exact.
    fn steady(&self, sets: &mut Sets, links: &[(u32, u32)], rules: &mut [Rule]) {
        const FILLED: f64 = 0.2;
        let share = |i: u32| self.cells[i as usize].moments[0];
        let mut held = vec![false; rules.len()];
        for slot in 0..rules.len() as u32 {
            if share(slot / 4) >= FILLED {
                held[sets.find(slot) as usize] = true;
            }
        }
        // What a held corner hangs on is held through it. Without this, two corners could each take
        // their value from the other.
        let mut todo: Vec<u32> = (0..held.len() as u32).filter(|&i| held[i as usize]).collect();
        while let Some(i) = todo.pop() {
            if let Rule::Between(a, b) = rules[i as usize] {
                for c in [a, b] {
                    if !std::mem::replace(&mut held[c as usize], true) {
                        todo.push(c);
                    }
                }
            }
        }
        const NONE: u32 = u32::MAX;
        let mut root: Vec<u32> = (0..self.cells.len() as u32)
            .map(|i| if share(i) >= FILLED { i } else { NONE })
            .collect();
        for _ in 0..2 {
            // The fullest neighbour wins, whatever the order.
            let mut found: Vec<(u32, u32)> = Vec::new();
            for &(i, j) in links {
                for (a, b) in [(i, j), (j, i)] {
                    if root[a as usize] == NONE && root[b as usize] != NONE {
                        found.push((a, root[b as usize]));
                    }
                }
            }
            found.sort_unstable_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(share(b.1).total_cmp(&share(a.1)))
                    .then(a.1.cmp(&b.1))
            });
            for (a, b) in found {
                if root[a as usize] == NONE {
                    root[a as usize] = b;
                }
            }
        }
        for slot in 0..rules.len() as u32 {
            let set = sets.find(slot) as usize;
            let from = root[slot as usize / 4];
            if held[set] || from == NONE || !matches!(rules[set], Rule::Free) {
                continue;
            }
            let s = self.square(&self.cells[slot as usize / 4]);
            let k = slot % 4;
            let p = s.corner(k as usize);
            let weights = corner_weights(self.square(&self.cells[from as usize]).local(p));
            rules[set] = Rule::Beyond([0, 1, 2, 3].map(|c| sets.find(from * 4 + c)), weights);
        }
    }

    fn follow(&mut self, set: u32, share: f64, rules: &[Rule], free: &mut [u32], deep: u8) {
        match rules[set as usize] {
            // Halfway points lead to larger squares, and carried ones only to held corners, so the
            // chain always ends.
            Rule::Between(a, b) if deep < DEPTH => {
                self.follow(a, share / 2.0, rules, free, deep + 1);
                self.follow(b, share / 2.0, rules, free, deep + 1);
            }
            Rule::Beyond(sets, weights) if deep < DEPTH => {
                for (set, w) in sets.into_iter().zip(weights).filter(|(_, w)| *w != 0.0) {
                    self.follow(set, share * w, rules, free, deep + 1);
                }
            }
            _ => {
                let id = &mut free[set as usize];
                if *id == u32::MAX {
                    *id = self.free as u32;
                    self.free += 1;
                }
                self.parts.push((*id, share));
            }
        }
    }

    /// Adds up shares of the same value, which can be reached by more than one way.
    fn merge_parts(&mut self, start: usize) {
        self.parts[start..].sort_unstable_by_key(|p| p.0);
        let mut to = start;
        for i in start + 1..self.parts.len() {
            if self.parts[i].0 == self.parts[to].0 {
                self.parts[to].1 += self.parts[i].1;
            } else {
                to += 1;
                self.parts[to] = self.parts[i];
            }
        }
        self.parts.truncate(to + 1);
    }

    pub(crate) fn nodes(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    /// The free values a corner follows, and by how much.
    pub(crate) fn ties(&self, node: u32) -> &[(u32, f64)] {
        &self.parts[self.starts[node as usize] as usize..self.starts[node as usize + 1] as usize]
    }

    /// Hands a square's matrix on to the free values its corners follow.
    pub(crate) fn scatter(&self, nodes: &[u32; 4], k: &[[f64; 4]; 4], mut put: impl FnMut(u32, u32, f64)) {
        for (&a, row) in nodes.iter().zip(k) {
            for (&b, v) in nodes.iter().zip(row) {
                for &(i, wa) in self.ties(a) {
                    self.ties(b).iter().for_each(|&(j, wb)| put(i, j, v * wa * wb));
                }
            }
        }
    }

    /// Corner values from free values.
    pub(crate) fn spread_out(&self, free: &[f64]) -> Vec<f64> {
        let one = |i| self.ties(i as u32).iter().map(|&(j, w)| w * free[j as usize]).sum();
        (0..self.nodes()).map(one).collect()
    }

    pub(crate) fn square(&self, cell: &Cell) -> Square {
        self.root.map_or(
            Square {
                min: [0.0; 2],
                side: 1.0,
            },
            |r| square(r, cell.key),
        )
    }

    /// The middle of the copper in a square.
    pub(crate) fn middle(&self, cell: &Cell) -> Xy {
        let sq = self.square(cell);
        [0, 1].map(|k| sq.min[k] + sq.side * cell.moments[k + 1] / cell.moments[0])
    }

    /// Whether a piece of copper has its square to itself.
    pub(crate) fn alone(&self, i: usize) -> bool {
        let same = |j: Option<usize>| j.and_then(|j| self.codes.get(j)) == Some(&self.codes[i]);
        !same(i.checked_sub(1)) && !same(Some(i + 1))
    }

    /// The piece of copper at a place.
    pub(crate) fn find(&self, p: Xy) -> Option<usize> {
        self.last_in(p, |c| c.clip.as_ref().is_none_or(|c| c.contains(p)))
    }

    /// Some piece of copper in the same square as a place, even if the place itself is bare.
    pub(crate) fn beneath(&self, p: Xy) -> Option<usize> {
        self.last_in(p, |_| true)
    }

    /// The piece of copper at a place, or else one in the same square, or else in the nearest.
    pub(crate) fn near(&self, p: Xy) -> Option<usize> {
        let here = self.find(p).or_else(|| self.beneath(p));
        // Only a few places lie just outside every square, so looking around them is cheap enough.
        here.or_else(|| {
            let steps = (0..8).map(|i| 3f64.powi(i) * 1e3);
            let around = |r: f64| {
                (0..8)
                    .map(move |k| (k as f64 * std::f64::consts::FRAC_PI_4).sin_cos())
                    .map(move |d| [p[0] + r * d.1, p[1] + r * d.0])
            };
            steps.flat_map(around).find_map(|q| self.beneath(q))
        })
    }

    /// Takes over an answer from another mesh of the same copper.
    pub(crate) fn carry(&self, old: &Sheet, values: &[f64], out: &mut [f64]) {
        let nodes = old.spread_out(values);
        for c in &self.cells {
            let sq = self.square(c);
            let Some(from) = old.near(self.middle(c)) else { continue };
            let cell = &old.cells[from];
            let big = old.square(cell);
            for (k, &n) in c.nodes.iter().enumerate() {
                let [(i, _)] = self.ties(n) else { continue };
                let w = corner_weights(big.local(sq.corner(k)));
                out[*i as usize] = (0..4).map(|q| w[q] * nodes[cell.nodes[q] as usize]).sum();
            }
        }
    }

    /// How far the slope inside each square is from a smoothed one, squared and summed over its
    /// copper. The smoothed slope is closer to the truth, so this measures the error (Zienkiewicz
    /// and Zhu, 1987).
    pub(crate) fn roughness(&self, nodes: &[f64]) -> Vec<f64> {
        let mut slopes = vec![[0.0; 2]; self.nodes()];
        let mut weight = vec![0.0; self.nodes()];
        for c in &self.cells {
            let sq = self.square(c);
            let mid = [c.moments[1] / c.moments[0], c.moments[2] / c.moments[0]];
            let g = slope(c.nodes.map(|n| nodes[n as usize]), mid).map(|g| g / sq.side);
            let w = c.moments[0] * sq.side * sq.side;
            for &n in &c.nodes {
                weight[n as usize] += w;
                (0..2).for_each(|k| slopes[n as usize][k] += w * g[k]);
            }
        }
        let (mut free, mut share) = (vec![[0.0; 2]; self.free], vec![0.0; self.free]);
        for n in 0..self.nodes() {
            // Corners carried on from elsewhere have nothing of their own to add.
            let ties = self.ties(n as u32);
            for &(i, w) in ties.iter().filter(|_| ties.iter().all(|t| t.1 > 0.0)) {
                let i = i as usize;
                share[i] += w * weight[n];
                (0..2).for_each(|k| free[i][k] += w * slopes[n][k]);
            }
        }
        for (f, s) in free.iter_mut().zip(&share).filter(|(_, s)| **s > 0.0) {
            *f = f.map(|v| v / s);
        }
        let smooth = [0, 1].map(|k| self.spread_out(&free.iter().map(|f| f[k]).collect::<Vec<_>>()));
        let one = |c: &Cell| {
            let v = c.nodes.map(|n| nodes[n as usize]);
            let side = self.square(c).side;
            let mut gap = 0.0;
            for (j, &n) in c.nodes.iter().enumerate() {
                let g = slope(v, [(j & 1) as f64, (j >> 1) as f64]);
                (0..2).for_each(|k| gap += (g[k] / side - smooth[k][n as usize]).powi(2));
            }
            gap / 4.0 * c.moments[0] * side * side
        };
        self.cells.iter().map(one).collect()
    }

    fn last_in(&self, p: Xy, good: impl Fn(&Cell) -> bool) -> Option<usize> {
        let l = self.root?.local(p);
        if !l.iter().all(|v| (0.0..1.0).contains(v)) {
            return None;
        }
        let n = (1u64 << DEPTH) as f64;
        let key = Key {
            level: DEPTH,
            x: (l[0] * n) as u32,
            y: (l[1] * n) as u32,
        };
        let mut i = self.codes.partition_point(|&c| c <= key.code());
        while i > 0 {
            i -= 1;
            let cell = &self.cells[i];
            let shift = DEPTH - cell.key.level;
            if (key.x >> shift, key.y >> shift) != (cell.key.x, cell.key.y) {
                return None;
            }
            if good(cell) {
                return Some(i);
            }
        }
        None
    }

    /// Calls `each` for every square that some outlines touch, with what they cover there. `None`
    /// is all of it.
    pub(crate) fn overlay(&self, rings: &[Vec<Point>], mut each: impl FnMut(usize, Option<&Clip>)) {
        if let Some(root) = self.root {
            let mut clip = Clip::new(rings);
            for axis in 0..2 {
                clip = clip
                    .half(axis, root.min[axis], true)
                    .half(axis, root.min[axis] + root.side, false);
            }
            self.descend(Key::ROOT, clip, 0..self.cells.len(), &mut each);
        }
    }

    fn descend(
        &self,
        key: Key,
        clip: Clip,
        cells: std::ops::Range<usize>,
        each: &mut impl FnMut(usize, Option<&Clip>),
    ) {
        if cells.is_empty() || clip.points.is_empty() {
            return;
        }
        let s = square(
            self.root.unwrap_or(Square {
                min: [0.0; 2],
                side: 1.0,
            }),
            key,
        );
        match look(&clip, s) {
            Look::Empty => {}
            Look::Full => cells.for_each(|i| each(i, None)),
            _ if self.cells[cells.start].key == key => cells.for_each(|i| each(i, Some(&clip))),
            _ => {
                let mut from = cells.start;
                for (i, part) in clip.quarters(s.mid()).into_iter().enumerate() {
                    let next = key.child(i as u32);
                    let end = next.code() + (1u64 << (2 * (DEPTH - next.level)));
                    let to = from + self.codes[from..cells.end].partition_point(|&c| c < end);
                    self.descend(next, part, from..to, each);
                    from = to;
                }
            }
        }
    }

    /// The share of each square that some outlines cover.
    #[cfg(test)]
    fn coverage(&self, rings: &[Vec<Point>]) -> Vec<Moments> {
        let mut out = vec![[0.0; 5]; self.cells.len()];
        self.overlay(rings, |i, clip| {
            out[i] = clip.map_or(FULL, |c| moments(c, self.square(&self.cells[i])));
        });
        out
    }
}

/// The squares that hold most of the error, for each of some meshes, and those inside them that
/// should be split as well. Each mesh comes with its errors and its smallest side.
pub(crate) fn worst_squares(sheets: &[(&Sheet, &[f64], f64)]) -> Vec<HashSet<Key>> {
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    for (s, (_, errors, _)) in sheets.iter().enumerate() {
        all.extend(errors.iter().enumerate().map(|(i, &e)| (e, s, i)));
    }
    all.par_sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let total: f64 = all.iter().map(|e| e.0).sum();
    let (mut sum, mut most) = (0.0, 0);
    while most < all.len() && sum < 0.8 * total && all[most].0 > 0.0 {
        sum += all[most].0;
        most += 1;
    }
    let mut out = vec![HashSet::new(); sheets.len()];
    let Some(least) = most.checked_sub(1).map(|i| all[i].0) else {
        return out;
    };
    for &(e, s, i) in &all[..most] {
        let (sheet, _, finest) = sheets[s];
        let cell = &sheet.cells[i];
        // Halving a square divides its error by about four, so the worst are split several times
        // at once.
        let times = 1 + ((e / least).log2() / 2.0) as u32;
        let room = (sheet.square(cell).side / finest).log2().max(0.0) as u32;
        cell.key.mark_deep(times.min(room).min(5), &mut out[s]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copper::{capsule, circle, join};
    use ecad_model::{MM, mm};

    const SIZES: Sizes = Sizes {
        largest: 1e6,
        smallest: 1e5,
    };

    fn sheet(rings: &[Vec<Point>]) -> Sheet {
        Sheet::new(rings, SIZES, &[], &HashSet::new())
    }

    fn area(s: &Sheet) -> f64 {
        s.cells
            .iter()
            .map(|c| c.moments[0] * s.square(c).side.powi(2))
            .sum::<f64>()
            / (MM * MM) as f64
    }

    fn slab(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![
            Point::mm(x0, y0),
            Point::mm(x1, y0),
            Point::mm(x1, y1),
            Point::mm(x0, y1),
        ]
    }

    #[test]
    fn the_mesh_holds_all_the_copper_and_no_more() {
        let mut hole = circle(Point::mm(5.0, 5.0), mm(1.3) as f64);
        hole.reverse();
        let s = sheet(&[slab(0.0, 0.0, 10.0, 7.0), hole]);
        let exact = 70.0 - std::f64::consts::PI * 1.69;
        assert!((area(&s) - exact).abs() < 1e-3, "{}", area(&s));
        assert!(s.find([mm(5.0) as f64, mm(5.0) as f64]).is_none());
        assert!(s.find([mm(1.0) as f64, mm(1.0) as f64]).is_some());
    }

    /// A straight track at any angle, with squares larger or smaller than it is wide, must accept
    /// an even slope along it as an exact solution: no current appears or vanishes on the way.
    #[test]
    fn a_slanted_track_is_exact_whatever_the_square_size() {
        for (angle, width) in [(0.0f64, 0.3), (17.0, 0.3), (45.0, 0.12), (73.0, 2.4)] {
            let dir = [angle.to_radians().cos(), angle.to_radians().sin()];
            let end = Point::mm(30.0 * dir[0], 30.0 * dir[1]);
            let s = sheet(&[capsule(Point::ZERO, end, mm(width) as f64)]);
            let mut flow = vec![0.0; s.free];
            let mut along = vec![0.0f64; s.free];
            for c in &s.cells {
                let (sq, k) = (s.square(c), stiffness(&c.moments));
                let v = |i: usize| (sq.corner(i)[0] * dir[0] + sq.corner(i)[1] * dir[1]) / MM as f64;
                for (a, row) in k.iter().enumerate() {
                    let i: f64 = (0..4).map(|b| row[b] * v(b)).sum();
                    for &(j, w) in s.ties(c.nodes[a]) {
                        flow[j as usize] += w * i;
                        if s.ties(c.nodes[a]).len() == 1 {
                            along[j as usize] = v(a);
                        }
                    }
                }
            }
            for i in 0..s.free {
                // The round ends reach one square's diagonal inwards.
                if (2.0..28.0).contains(&along[i]) {
                    // The slope is 1 V/mm, so the track carries `width` amps for 1 S per square.
                    assert!(flow[i].abs() < 1e-6 * width, "{angle}°: {} at {} mm", flow[i], along[i]);
                }
            }
        }
    }

    #[test]
    fn copper_across_a_gap_stays_apart() {
        // Two tracks closer together than one square, joined only at one end.
        let gap = 0.03;
        let u = [
            slab(0.0, 0.0, 10.0, 1.0),
            slab(0.0, 1.0 + gap, 10.0, 2.0),
            slab(-1.0, 0.0, 0.0, 2.0),
        ];
        for joined in [true, false] {
            let rings = join(&u[..if joined { 3 } else { 2 }], FillRule::NonZero);
            let s = sheet(&rings);
            let mut sets = Sets((0..s.free as u32).collect());
            for c in &s.cells {
                let all: Vec<u32> = c.nodes.iter().flat_map(|&n| s.ties(n)).map(|t| t.0).collect();
                all.iter().for_each(|&j| sets.join(all[0], j));
            }
            let mut value = |x: f64, y: f64| {
                let cell = &s.cells[s.find([mm(x) as f64, mm(y) as f64]).unwrap()];
                sets.find(s.ties(cell.nodes[0])[0].0)
            };
            assert_eq!(value(5.0, 0.5) == value(5.0, 1.5), joined);
        }
    }

    #[test]
    fn an_overlay_measures_the_part_it_covers() {
        let s = sheet(&[slab(0.0, 0.0, 10.0, 10.0)]);
        let disc = circle(Point::mm(4.0, 4.0), mm(2.0) as f64);
        let cover = s.coverage(std::slice::from_ref(&disc));
        let total: f64 = s
            .cells
            .iter()
            .zip(&cover)
            .map(|(c, m)| m[0] * s.square(c).side.powi(2))
            .sum();
        assert!((total / 1e12 - std::f64::consts::PI * 4.0).abs() < 1e-3);
        // Exact up to the fourth power.
        let sq = Square {
            min: [0.0; 2],
            side: 1.0,
        };
        let half = Clip {
            points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
            ends: vec![3],
        };
        let got: f64 = quadrature(&half, sq).iter().map(|([x, y], w)| x * x * y * y * w).sum();
        assert!((got - 1.0 / 18.0).abs() < 1e-12, "{got}");
    }
}

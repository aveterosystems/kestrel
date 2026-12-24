//! How far light travels along a net's copper from the place that was clicked.
//!
//! Tracks, pads and vias are joined where one ends inside another. Filled areas become a grid of
//! small squares, so light goes round the gaps in a plane and comes out where the next via joins it.

use std::{cmp::Reverse, collections::BinaryHeap, collections::HashMap, ops::Range};

use ecad_model::*;
use rayon::prelude::*;

use crate::{
    geometry::{self, Solid},
    mesh::{self, Vertex, local},
    pick::{net, solids},
    scene::{Class, Item, LIT, Prim, Scene, bits, copper_mask},
};

/// Squares along the longer side of the grid.
const SQUARES: i64 = 220;
/// Copper this close counts as touching.
const NEAR: f64 = 1000.0;
const NEVER: u64 = u64::MAX;

/// A lit net, ready to draw. Make one with [`Scene::light`] away from the drawing thread.
#[derive(Debug, Default)]
pub struct Light {
    pub nets: Vec<NetId>,
    /// The furthest the light goes, in nanometres.
    pub reach: f64,
    pub(crate) prims: Vec<Prim>,
    /// Layer, copper layers and place in `prims`.
    pub(crate) runs: Vec<(usize, u32, Range<u32>)>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    /// Places in the scene's fills.
    pub(crate) fills: Vec<usize>,
    pub(crate) field: Option<Field>,
}

/// The distance in each square of each layer that has lit areas, as a share of the furthest.
#[derive(Debug)]
pub(crate) struct Field {
    pub layers: Vec<LayerId>,
    pub min: Point,
    pub square: i64,
    pub size: [i64; 2],
    pub data: Vec<u8>,
}

impl Field {
    fn cell(&self, p: Point) -> [i64; 2] {
        [
            (p.x - self.min.x).div_euclid(self.square),
            (p.y - self.min.y).div_euclid(self.square),
        ]
    }

    fn middle(&self, x: i64, y: i64) -> Point {
        self.min + Point::new(x * self.square + self.square / 2, y * self.square + self.square / 2)
    }

    fn id(&self, layer: usize, x: i64, y: i64) -> usize {
        layer * (self.size[0] * self.size[1]) as usize + (y * self.size[0] + x) as usize
    }

    /// Marks every square that holds any of the copper.
    fn raster(&self, rings: &[&Vec<Point>], out: &mut [bool]) {
        let [w, h] = self.size;
        let mut rows: Vec<Vec<i64>> = vec![vec![]; h as usize];
        for ring in rings {
            for (a, b) in geometry::edges(ring) {
                let steps = (a.distance(b) / self.square as f64 * 2.0).ceil().max(1.0) as i64;
                for i in 0..=steps {
                    let [x, y] = self.cell(a + Point::new((b.x - a.x) * i / steps, (b.y - a.y) * i / steps));
                    if (0..w).contains(&x) && (0..h).contains(&y) {
                        out[(y * w + x) as usize] = true;
                    }
                }
                let (low, high) = (a.y.min(b.y), a.y.max(b.y));
                let first = (low - self.min.y - self.square / 2).div_euclid(self.square);
                for y in first.max(0)..h {
                    let line = self.middle(0, y).y;
                    if line >= high {
                        break;
                    }
                    if line >= low {
                        rows[y as usize]
                            .push(a.x + ((b.x - a.x) as f64 * (line - a.y) as f64 / (b.y - a.y) as f64) as i64);
                    }
                }
            }
        }
        for (y, mut row) in rows.into_iter().enumerate() {
            row.sort_unstable();
            for pair in row.as_chunks::<2>().0 {
                let square = |x: i64| (x - self.min.x).div_euclid(self.square).clamp(0, w - 1);
                let from = y as i64 * w;
                out[(from + square(pair[0])) as usize..=(from + square(pair[1])) as usize].fill(true);
            }
        }
    }
}

/// Copper that light goes along: one place for a pad or via, two for the ends of a track.
struct Piece {
    item: Item,
    solids: Vec<Solid>,
    copper: u32,
    first: usize,
    length: f64,
}

fn ends(board: &Board, item: Item) -> (Vec<Point>, f64) {
    match item {
        Item::Track(i) => match board.tracks[i as usize].shape {
            TrackShape::Line { start, end } => (vec![start, end], start.distance(end)),
            TrackShape::Arc(a) => (vec![a.start, a.end], a.length()),
        },
        Item::Via(i) => (vec![board.vias[i as usize].at], 0.0),
        Item::Pad(i, k) => {
            let f = &board.footprints[i as usize];
            (vec![geometry::pad_centre(&f.pads[k as usize], &f.place)], 0.0)
        }
        _ => (vec![], 0.0),
    }
}

impl Piece {
    /// From a place on this copper to each of its own places.
    fn steps(&self, places: &[Point], from: Point) -> Vec<(usize, u64)> {
        if !matches!(self.item, Item::Track(_)) {
            return vec![(self.first, from.distance(places[self.first]) as u64)];
        }
        let t = match self.solids.as_slice() {
            [Solid::Line { a, b, .. }] => geometry::along(from, *a, *b),
            _ => {
                let (a, b) = (from.distance(places[self.first]), from.distance(places[self.first + 1]));
                if a + b == 0.0 { 0.0 } else { a / (a + b) }
            }
        };
        vec![
            (self.first, (t * self.length) as u64),
            (self.first + 1, ((1.0 - t) * self.length) as u64),
        ]
    }

    fn miss(&self, p: Point) -> f64 {
        self.solids.iter().map(|s| s.distance(p)).fold(f64::MAX, f64::min)
    }
}

impl Scene {
    /// Lights nets from the place that was clicked, or from any pad when there was none.
    pub fn light(&self, nets: &[NetId], from: Option<Point>) -> Light {
        let board = &self.board;
        let items = nets
            .iter()
            .filter(|n| **n != NetId::NONE)
            .filter_map(|n| self.copper.get(n.0 as usize))
            .flatten();
        let mut places: Vec<Point> = vec![];
        let mut pieces: Vec<Piece> = vec![];
        let mut by_item: HashMap<Item, usize> = HashMap::new();
        for &item in items {
            let (at, length) = ends(board, item);
            by_item.insert(item, pieces.len());
            pieces.push(Piece {
                item,
                solids: solids(board, item),
                copper: self.copper_of(item),
                first: places.len(),
                length,
            });
            places.extend(at);
        }
        let fills: Vec<usize> = (0..self.fills.len())
            .filter(|&i| nets.contains(&self.fills[i].net) && self.fills[i].net != NetId::NONE)
            .collect();
        let outline = |i: usize| {
            let (z, f) = self.fills[i].zone;
            &board.zones[z as usize].fills[f as usize].outline
        };

        // Where one piece ends inside another.
        let owner = |place: usize| pieces.partition_point(|p| p.first <= place) - 1;
        let joints: Vec<(usize, usize, u64)> = (0..places.len())
            .into_par_iter()
            .flat_map_iter(|i| {
                let (at, me) = (places[i], owner(i));
                let around = Rect::around([at]).grown(NEAR as Nm);
                let hits: Vec<_> = self
                    .index
                    .near(&around)
                    .filter_map(|e| by_item.get(&e.item).copied())
                    .filter(|&k| k != me && pieces[k].copper & pieces[me].copper != 0)
                    .filter(|&k| {
                        net(board, pieces[k].item) == net(board, pieces[me].item) && pieces[k].miss(at) <= NEAR
                    })
                    .collect();
                hits.into_iter()
                    .flat_map(|k| pieces[k].steps(&places, at))
                    .map(move |(to, d)| (i, to, d))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut next: Vec<Vec<(usize, u64)>> = vec![vec![]; places.len()];
        for (a, b, d) in joints {
            next[a].push((b, d));
            next[b].push((a, d));
        }
        for p in pieces.iter().filter(|p| matches!(p.item, Item::Track(_))) {
            next[p.first].push((p.first + 1, p.length as u64));
            next[p.first + 1].push((p.first, p.length as u64));
        }

        // The filled areas, all on one grid.
        let bounds = Rect::around(fills.iter().flat_map(|&i| outline(i)).copied());
        let mut field = (!bounds.is_empty()).then(|| {
            let size = bounds.max - bounds.min;
            let square = (size.x.max(size.y) / SQUARES).max(MM / 10);
            let mut layers: Vec<LayerId> = fills.iter().map(|&i| self.fills[i].layer).collect();
            layers.sort_unstable();
            layers.dedup();
            Field {
                layers,
                min: bounds.min - Point::new(square, square),
                square,
                size: [size.x / square + 3, size.y / square + 3],
                data: vec![],
            }
        });
        let squares = field.as_ref().map_or(0, |f| (f.size[0] * f.size[1]) as usize);
        let mut filled = vec![false; field.as_ref().map_or(0, |f| f.layers.len()) * squares];
        let mut enter: HashMap<usize, Vec<(usize, u64)>> = HashMap::new();
        if let Some(f) = &field {
            filled.par_chunks_mut(squares).zip(&f.layers).for_each(|(out, l)| {
                let rings: Vec<_> = fills
                    .iter()
                    .filter(|&&i| self.fills[i].layer == *l)
                    .map(|&i| outline(i))
                    .collect();
                f.raster(&rings, out);
            });
            let bit: Vec<u32> = f
                .layers
                .iter()
                .map(|&l| copper_mask(board, [l].into_iter().collect()))
                .collect();
            for (i, &at) in places.iter().enumerate() {
                let piece = &pieces[owner(i)];
                // Spokes reach into a pad, so any copper under it will do. A track joins only at its end.
                let area = if matches!(piece.item, Item::Track(_)) {
                    Rect::around([at])
                } else {
                    piece.solids.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()))
                };
                let (lo, hi) = (f.cell(area.min), f.cell(area.max));
                for layer in (0..bit.len()).filter(|&l| bit[l] & piece.copper != 0) {
                    for y in lo[1].max(0)..=hi[1].min(f.size[1] - 1) {
                        for x in lo[0].max(0)..=hi[0].min(f.size[0] - 1) {
                            let id = f.id(layer, x, y);
                            if filled[id] {
                                let d = at.distance(f.middle(x, y)) as u64;
                                enter.entry(id).or_default().push((i, d));
                                next[i].push((places.len() + id, d));
                            }
                        }
                    }
                }
            }
        }

        // Where to start: on a piece, else in an area, else the nearest piece.
        let nearest = |p: Point| pieces.iter().map(|k| (k.miss(p), k)).min_by(|a, b| a.0.total_cmp(&b.0));
        let first = pieces
            .iter()
            .find(|p| matches!(p.item, Item::Pad(..)))
            .or(pieces.first());
        let from = from.or(first.map(|p| places[p.first])).unwrap_or(bounds.min);
        let mut starts = vec![];
        let hit = nearest(from);
        if let (Some(f), false) = (&field, hit.as_ref().is_some_and(|h| h.0 <= NEAR)) {
            let [x, y] = f.cell(from);
            if (0..f.size[0]).contains(&x) && (0..f.size[1]).contains(&y) {
                let on = (0..f.layers.len()).map(|l| f.id(l, x, y)).find(|&id| filled[id]);
                starts.extend(on.map(|id| (places.len() + id, 0)));
            }
        }
        if starts.is_empty()
            && let Some((_, piece)) = hit
        {
            starts = piece.steps(&places, from);
        }

        // Dijkstra over the pieces and the squares together.
        let mut far = vec![NEVER; places.len() + filled.len()];
        let mut todo = BinaryHeap::new();
        let reach = |todo: &mut BinaryHeap<_>, far: &mut Vec<u64>, to: usize, d: u64| {
            if d < far[to] {
                far[to] = d;
                todo.push(Reverse((d, to)));
            }
        };
        starts.iter().for_each(|&(to, d)| reach(&mut todo, &mut far, to, d));
        while let Some(Reverse((d, at))) = todo.pop() {
            if d > far[at] {
                continue;
            }
            if at < places.len() {
                next[at]
                    .iter()
                    .for_each(|&(to, step)| reach(&mut todo, &mut far, to, d + step));
                continue;
            }
            let Some(f) = &field else { continue };
            let id = at - places.len();
            for &(to, step) in enter.get(&id).into_iter().flatten() {
                reach(&mut todo, &mut far, to, d + step);
            }
            let (layer, rest) = (id / squares, (id % squares) as i64);
            let (x, y) = (rest % f.size[0], rest / f.size[0]);
            // The grid has an empty border, so every neighbour of copper is on it.
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if !(0..f.size[0]).contains(&nx) || !(0..f.size[1]).contains(&ny) {
                    continue;
                }
                let to = f.id(layer, nx, ny);
                if filled[to] {
                    let step = if dx != 0 && dy != 0 {
                        f.square as f64 * std::f64::consts::SQRT_2
                    } else {
                        f.square as f64
                    };
                    reach(&mut todo, &mut far, places.len() + to, d + step as u64);
                }
            }
        }

        // Copper that nothing joins yet lights as if the light flew there.
        let whole = far.iter().filter(|d| **d != NEVER).max().copied().unwrap_or(0);
        let whole = whole.max(1) as f64;
        let share = |d: u64, at: Point| {
            if d == NEVER {
                (from.distance(at) / whole).min(1.0)
            } else {
                d as f64 / whole
            }
        };
        let mut out = Light {
            nets: nets.to_vec(),
            reach: whole,
            fills,
            ..Default::default()
        };
        // Alike next to alike makes few runs, and each run costs a draw.
        let mut order: Vec<&Piece> = pieces.iter().collect();
        order.sort_by_key(|p| match p.item {
            Item::Track(i) => (board.tracks[i as usize].layer.0 as usize, p.copper),
            _ => (LIT, p.copper),
        });
        for p in order {
            let d = |i: usize| share(far[p.first + i], places[p.first + i]);
            let (start, end, layer, class) = match p.item {
                Item::Track(i) => (d(0), d(1), board.tracks[i as usize].layer.0 as usize, Class::Track),
                Item::Via(_) => (d(0), d(0), LIT, Class::Via),
                _ => (d(0), d(0), LIT, Class::Pad),
            };
            let pack = |a: f64, b: f64| (a * 65535.0) as u32 | ((b * 65535.0) as u32) << 16;
            let n = p.solids.len() as f64;
            for (i, s) in p.solids.iter().enumerate() {
                let first = out.prims.len() as u32;
                let at = |i: f64| start + (end - start) * i / n;
                let (mut a, mut b) = (at(i as f64), at(i as f64 + 1.0));
                if let Solid::Arc { back: true, .. } = s {
                    (a, b) = (b, a);
                }
                if let Solid::Poly(rings) = s {
                    let rings: Vec<_> = rings
                        .iter()
                        .map(|r| r.iter().map(|&p| local(p, self.origin)).collect())
                        .collect();
                    let bits = bits(0, class, layer) | ((start * 65535.0) as u32) << 16;
                    for m in mesh::fill(&rings, &[], bits, &[0.0]) {
                        let v = out.vertices.len() as u32;
                        out.vertices.extend(m.vertices);
                        out.indices.extend(m.indices.iter().map(|i| i + v));
                        out.prims.extend(m.edges.iter().map(|e| Prim {
                            mask: pack(start, start),
                            ..Prim::edge(e, class, layer)
                        }));
                    }
                } else {
                    out.prims
                        .extend(Prim::new(s, class, layer, self.origin).map(|p| Prim { mask: pack(a, b), ..p }));
                }
                let run = first..out.prims.len() as u32;
                match out.runs.last_mut() {
                    Some(last) if last.0 == layer && last.1 == p.copper => last.2.end = run.end,
                    _ => out.runs.push((layer, p.copper, run)),
                }
            }
        }
        if let Some(f) = &mut field {
            let value = |x: i64, y: i64, id: usize| (share(far[places.len() + id], f.middle(x, y)) * 255.0) as u8;
            let mut data = vec![255u8; filled.len()];
            for layer in 0..f.layers.len() {
                for y in 0..f.size[1] {
                    for x in 0..f.size[0] {
                        let id = f.id(layer, x, y);
                        // Squares beside copper take its value, so blending across an edge does not go dark.
                        let around = || {
                            let side = [
                                (0, 0),
                                (-1, 0),
                                (1, 0),
                                (0, -1),
                                (0, 1),
                                (-1, -1),
                                (1, -1),
                                (-1, 1),
                                (1, 1),
                            ];
                            side.into_iter()
                                .map(|(i, j)| (x + i, y + j))
                                .filter(|&(i, j)| (0..f.size[0]).contains(&i) && (0..f.size[1]).contains(&j))
                                .find(|&(i, j)| filled[f.id(layer, i, j)])
                        };
                        if let Some((i, j)) = around() {
                            data[id] = value(i, j, f.id(layer, i, j));
                        }
                    }
                }
            }
            f.data = data;
        }
        out.field = field;
        out
    }
}

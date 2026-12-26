//! Filled copper, kept so that it is quick to ask what lies at or around a place.

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use ecad_model::{Board, LayerId, NetId, Nm, Point, Rect};

/// Side of the squares that edges are sorted into.
const CELL: Nm = 500_000;
/// How many ways are looked from a place.
pub const WAYS: usize = 32;

/// All filled areas and drawn shapes of a board, by layer.
pub struct Areas {
    layers: HashMap<LayerId, Grid>,
}

struct Edge {
    from: Point,
    to: Point,
    outline: u32,
}

struct Grid {
    corner: Point,
    columns: i64,
    rows: i64,
    /// Which edges touch each square.
    cells: Vec<Vec<u32>>,
    edges: Vec<Edge>,
    /// Of each outline.
    nets: Vec<NetId>,
}

/// The nearest copper seen from a place, each way: how far off it is, and its net.
pub type Seen = [Option<(f64, NetId)>; WAYS];

impl Areas {
    pub fn new(board: &Board) -> Self {
        let mut outlines: HashMap<LayerId, Vec<(NetId, Vec<Point>)>> = HashMap::new();
        let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
        for zone in zones.filter(|z| z.keepout.is_none()) {
            for fill in &zone.fills {
                let on_layer = outlines.entry(fill.layer).or_default();
                on_layer.push((zone.net, fill.outline.clone()));
            }
        }
        for layer in board.copper() {
            for shape in board.shapes.iter().filter(|s| s.layer == layer) {
                let mut rings = Vec::new();
                crate::copper::shape(shape, &mut rings);
                let rings = rings.into_iter().map(|ring| (shape.net, ring));
                outlines.entry(layer).or_default().extend(rings);
            }
        }
        let layers = outlines.into_iter().map(|(layer, all)| (layer, Grid::new(&all)));
        Self {
            layers: layers.collect(),
        }
    }

    /// The net of the area at a place, if there is any copper.
    pub fn at(&self, layer: LayerId, place: Point) -> Option<NetId> {
        self.layers.get(&layer)?.at(place)
    }

    /// What is seen from a place without copper, up to a distance.
    pub fn around(&self, layer: LayerId, place: Point, reach: Nm) -> Seen {
        self.layers.get(&layer).map_or([None; WAYS], |g| g.around(place, reach))
    }
}

impl Grid {
    fn new(outlines: &[(NetId, Vec<Point>)]) -> Self {
        let bounds = Rect::around(outlines.iter().flat_map(|(_, o)| o.iter().copied()));
        let size = |from: Nm, to: Nm| ((to - from).max(0) / CELL) + 1;
        let (columns, rows) = match bounds.is_empty() {
            true => (1, 1),
            false => (size(bounds.min.x, bounds.max.x), size(bounds.min.y, bounds.max.y)),
        };
        let mut grid = Self {
            corner: bounds.min,
            columns,
            rows,
            cells: vec![Vec::new(); (columns * rows) as usize],
            edges: Vec::new(),
            nets: outlines.iter().map(|(net, _)| *net).collect(),
        };
        for (outline, (_, points)) in outlines.iter().enumerate() {
            for (&from, &to) in points.iter().zip(points.iter().cycle().skip(1)) {
                let number = grid.edges.len() as u32;
                let touched: Vec<usize> = grid.touched(Rect::around([from, to])).collect();
                touched.into_iter().for_each(|cell| grid.cells[cell].push(number));
                grid.edges.push(Edge {
                    from,
                    to,
                    outline: outline as u32,
                });
            }
        }
        grid
    }

    /// The squares that a box touches.
    fn touched(&self, area: Rect) -> impl Iterator<Item = usize> + use<> {
        let column = |x: Nm| (x - self.corner.x).div_euclid(CELL);
        let row = |y: Nm| (y - self.corner.y).div_euclid(CELL);
        let columns = column(area.min.x).max(0)..=column(area.max.x).min(self.columns - 1);
        let rows = row(area.min.y).max(0)..=row(area.max.y).min(self.rows - 1);
        let wide = self.columns;
        rows.flat_map(move |r| columns.clone().map(move |c| (r * wide + c) as usize))
    }

    /// Counts how often a line to the right crosses each outline. An odd count means inside.
    fn at(&self, place: Point) -> Option<NetId> {
        let far = self.corner.x + self.columns * CELL;
        let line = Rect::around([place, Point::new(far.max(place.x), place.y)]);
        let mut crossed: HashMap<u32, HashSet<u32>> = HashMap::new();
        for cell in self.touched(line) {
            for &number in &self.cells[cell] {
                let edge = &self.edges[number as usize];
                let (a, b) = (edge.from, edge.to);
                if (a.y > place.y) != (b.y > place.y) {
                    let share = (place.y - a.y) as f64 / (b.y - a.y) as f64;
                    if a.x as f64 + share * (b.x - a.x) as f64 > place.x as f64 {
                        crossed.entry(edge.outline).or_default().insert(number);
                    }
                }
            }
        }
        let inside = crossed.iter().filter(|(_, edges)| edges.len() % 2 == 1);
        inside.map(|(&outline, _)| outline).min().map(|o| self.nets[o as usize])
    }

    fn around(&self, place: Point, reach: Nm) -> Seen {
        let mut seen: Seen = [None; WAYS];
        let near = Rect::around([place]).grown(reach);
        for cell in self.touched(near) {
            for &number in &self.cells[cell] {
                let edge = &self.edges[number as usize];
                let net = self.nets[edge.outline as usize];
                for (way, nearest) in seen.iter_mut().enumerate() {
                    let least = nearest.map_or(reach as f64, |(d, _)| d);
                    if let Some(off) = edge.met(place, way).filter(|&d| d < least) {
                        *nearest = Some((off, net));
                    }
                }
            }
        }
        seen
    }
}

impl Edge {
    /// How far along one of the ways from a place this edge is crossed.
    fn met(&self, place: Point, way: usize) -> Option<f64> {
        let (sin, cos) = (way as f64 / WAYS as f64 * TAU).sin_cos();
        // Along the way, and across it.
        let turned = |p: Point| {
            let (x, y) = ((p.x - place.x) as f64, (p.y - place.y) as f64);
            (x * cos + y * sin, y * cos - x * sin)
        };
        let ((a, up), (b, down)) = (turned(self.from), turned(self.to));
        if (up > 0.0) == (down > 0.0) {
            return None;
        }
        Some(a + (b - a) * up / (up - down)).filter(|&d| d >= 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_boards::{GND, board, copper, round, slab};

    #[test]
    fn copper_is_where_it_was_drawn() {
        let mut b = board(2, 35.0, 1.0);
        let layer = LayerId(1);
        // A round hole of 2 mm in a sheet that spans many squares, and another net beside it.
        let sheet = vec![slab(-9.7, -6.3, 8.1, 7.9), round(1.3, 0.4, 1.0, 256)];
        copper(&mut b, GND, layer, sheet);
        copper(&mut b, NetId(3), layer, vec![slab(9.0, -6.0, 12.0, 6.0)]);
        let areas = Areas::new(&b);
        let wanted = |x: f64, y: f64| {
            let in_box = |[left, low, right, high]: [f64; 4]| (left..right).contains(&x) && (low..high).contains(&y);
            let in_hole = (x - 1.3).hypot(y - 0.4) < 1.0;
            match (
                in_box([-9.7, -6.3, 8.1, 7.9]) && !in_hole,
                in_box([9.0, -6.0, 12.0, 6.0]),
            ) {
                (true, _) => Some(GND),
                (_, true) => Some(NetId(3)),
                _ => None,
            }
        };
        for i in 0..60 {
            for j in 0..45 {
                let (x, y) = (-11.03 + 0.41 * f64::from(i), -8.07 + 0.37 * f64::from(j));
                assert_eq!(areas.at(layer, Point::mm(x, y)), wanted(x, y), "{x} {y}");
            }
        }
        assert_eq!(areas.at(LayerId(0), Point::ZERO), None);
        // From the middle of the hole its edge is 1 mm off, every way.
        for seen in areas.around(layer, Point::mm(1.3, 0.4), 1_500_000) {
            let (way, net) = seen.unwrap();
            assert!((way / 1e6 - 1.0).abs() < 1e-3 && net == GND, "{way}");
        }
        assert_eq!(areas.around(layer, Point::mm(1.3, 0.4), 900_000), [None; WAYS]);
    }
}

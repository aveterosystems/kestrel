//! Filled areas as a grid of small squares, which light goes through one by one.

use ecad_model::*;

use crate::geometry;

/// Squares along the longer side of the grid.
const SQUARES: i64 = 220;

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
    /// A grid over `bounds`, with an empty border so that every neighbour of copper is on it.
    pub(super) fn new(bounds: Rect, mut layers: Vec<LayerId>) -> Self {
        layers.sort_unstable();
        layers.dedup();
        let size = bounds.max - bounds.min;
        let square = (size.x.max(size.y) / SQUARES).max(MM / 10);
        Self {
            layers,
            min: bounds.min - Point::new(square, square),
            square,
            size: [size.x / square + 3, size.y / square + 3],
            data: vec![],
        }
    }

    /// Squares on each layer.
    pub(super) fn squares(&self) -> usize {
        (self.size[0] * self.size[1]) as usize
    }

    pub(super) fn cell(&self, p: Point) -> [i64; 2] {
        [
            (p.x - self.min.x).div_euclid(self.square),
            (p.y - self.min.y).div_euclid(self.square),
        ]
    }

    pub(super) fn middle(&self, x: i64, y: i64) -> Point {
        self.min + Point::new(x * self.square + self.square / 2, y * self.square + self.square / 2)
    }

    /// The place of a square in lists of all layers, or `None` beyond the grid.
    pub(super) fn id(&self, layer: usize, [x, y]: [i64; 2]) -> Option<usize> {
        let on = (0..self.size[0]).contains(&x) && (0..self.size[1]).contains(&y);
        on.then(|| layer * self.squares() + (y * self.size[0] + x) as usize)
    }

    /// Marks every square that holds any of the copper.
    pub(super) fn raster(&self, rings: &[&Vec<Point>], out: &mut [bool]) {
        let [w, h] = self.size;
        let mut rows: Vec<Vec<i64>> = vec![vec![]; h as usize];
        for (a, b) in rings.iter().flat_map(|r| geometry::edges(r)) {
            let steps = (a.distance(b) / self.square as f64 * 2.0).ceil().max(1.0) as i64;
            for i in 0..=steps {
                let at = self.cell(a + Point::new((b.x - a.x) * i / steps, (b.y - a.y) * i / steps));
                if let Some(id) = self.id(0, at) {
                    out[id] = true;
                }
            }
            self.crossings(a, b, &mut rows);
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

    /// Notes where an edge crosses the middle of each row.
    fn crossings(&self, a: Point, b: Point, rows: &mut [Vec<i64>]) {
        let (low, high) = (a.y.min(b.y), a.y.max(b.y));
        let first = (low - self.min.y - self.square / 2).div_euclid(self.square);
        for (y, row) in rows.iter_mut().enumerate().skip(first.max(0) as usize) {
            let line = self.middle(0, y as i64).y;
            if line >= high {
                break;
            }
            if line >= low {
                row.push(a.x + ((b.x - a.x) as f64 * (line - a.y) as f64 / (b.y - a.y) as f64) as i64);
            }
        }
    }
}

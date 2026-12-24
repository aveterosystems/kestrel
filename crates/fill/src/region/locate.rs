//! Finding edges by height, and so whether a point is on the copper.

use ecad_model::{Nm, Point, Rect};

use crate::outline::Ring;

/// A side of a ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Edge {
    pub ring: u32,
    /// The place in its ring of the point it starts from.
    pub from: u32,
    pub a: Point,
    pub b: Point,
}

impl Edge {
    /// Where the edge is at height `y`, which it must reach. A level edge gives its right end.
    pub fn x_at(&self, y: Nm) -> Nm {
        let (a, b) = (self.a, self.b);
        if a.y == b.y {
            return a.x.max(b.x);
        }
        a.x + ((b.x - a.x) as f64 * (y - a.y) as f64 / (b.y - a.y) as f64).round() as Nm
    }
}

/// The edges of some rings in level bands, so that few have to be looked at for one height.
pub(crate) struct Locator {
    bounds: Rect,
    height: Nm,
    bands: Vec<Vec<Edge>>,
}

impl Locator {
    pub fn new(rings: &[Ring]) -> Self {
        let bounds = Rect::around(rings.iter().flatten().copied());
        let count: usize = rings.iter().map(Vec::len).sum();
        let wanted = (count / 4).clamp(1, 4096);
        if bounds.is_empty() {
            return Self {
                bounds,
                height: 1,
                bands: Vec::new(),
            };
        }
        let height = (bounds.max.y - bounds.min.y) / wanted as Nm + 1;
        let mut bands = vec![Vec::new(); wanted];
        for (r, ring) in rings.iter().enumerate() {
            for (from, &a) in ring.iter().enumerate() {
                let b = ring[(from + 1) % ring.len()];
                let edge = Edge {
                    ring: r as u32,
                    from: from as u32,
                    a,
                    b,
                };
                let band = |y: Nm| ((y - bounds.min.y) / height) as usize;
                for list in &mut bands[band(a.y.min(b.y))..=band(a.y.max(b.y))] {
                    list.push(edge);
                }
            }
        }
        Self { bounds, height, bands }
    }

    /// The edges that may reach height `y`, and some that do not.
    pub(super) fn near(&self, y: Nm) -> &[Edge] {
        if self.bounds.is_empty() || y < self.bounds.min.y || y > self.bounds.max.y {
            return &[];
        }
        &self.bands[((y - self.bounds.min.y) / self.height) as usize]
    }

    pub fn contains(&self, p: Point) -> bool {
        if !self.bounds.contains(p) {
            return false;
        }
        let crossed = self.near(p.y).iter().filter(|e| {
            (e.a.y > p.y) != (e.b.y > p.y) && {
                let along = (p.y - e.a.y) as f64 / (e.b.y - e.a.y) as f64;
                (p.x as f64) < e.a.x as f64 + along * (e.b.x - e.a.x) as f64
            }
        });
        crossed.count() % 2 == 1
    }

    /// Whether a disc touches the copper.
    pub fn touches(&self, centre: Point, radius: f64) -> bool {
        if self.contains(centre) {
            return true;
        }
        let reach = radius.ceil() as Nm;
        if radius <= 0.0 || !self.bounds.grown(reach).contains(centre) {
            return false;
        }
        let band = |y: Nm| ((y.clamp(self.bounds.min.y, self.bounds.max.y) - self.bounds.min.y) / self.height) as usize;
        self.bands[band(centre.y - reach)..=band(centre.y + reach)]
            .iter()
            .flatten()
            .any(|e| distance_to_line(centre, e.a, e.b) <= radius)
    }
}

impl Locator {
    /// Whether a shape touches the copper.
    pub fn meets(&self, shape: &[Ring]) -> bool {
        let crossed = shape.iter().any(|ring| {
            let next = ring.iter().cycle().skip(1);
            ring.iter().zip(next).any(|(&a, &b)| self.crosses(a, b))
        });
        crossed || shape.iter().filter_map(|r| r.first()).any(|&p| self.contains(p)) || self.holds_no_more_than(shape)
    }

    /// Whether some of the copper lies wholly inside the shape.
    fn holds_no_more_than(&self, shape: &[Ring]) -> bool {
        let bounds = Rect::around(shape.iter().flatten().copied());
        let starts = self.bands.iter().flatten().filter(|e| e.from == 0);
        let mut near = starts.filter(|e| bounds.contains(e.a)).peekable();
        near.peek().is_some() && {
            let inside = Self::new(shape);
            near.any(|e| inside.contains(e.a))
        }
    }

    fn crosses(&self, a: Point, b: Point) -> bool {
        let line = Rect::around([a, b]);
        if !line.intersects(&self.bounds) {
            return false;
        }
        let band = |y: Nm| ((y.clamp(self.bounds.min.y, self.bounds.max.y) - self.bounds.min.y) / self.height) as usize;
        self.bands[band(line.min.y)..=band(line.max.y)]
            .iter()
            .flatten()
            .any(|e| line.intersects(&Rect::around([e.a, e.b])) && lines_cross(a, b, e.a, e.b))
    }
}

/// Whether two lines meet, touching ends included.
fn lines_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |o: Point, p: Point, q: Point| {
        let (u, v) = (p - o, q - o);
        (u.x as i128 * v.y as i128 - u.y as i128 * v.x as i128).signum()
    };
    side(a, b, c) * side(a, b, d) <= 0 && side(c, d, a) * side(c, d, b) <= 0
}

pub(crate) fn distance_to_line(p: Point, a: Point, b: Point) -> f64 {
    let (d, q) = (b - a, p - a);
    let (dx, dy, qx, qy) = (d.x as f64, d.y as f64, q.x as f64, q.y as f64);
    let length = dx * dx + dy * dy;
    let along = if length == 0.0 {
        0.0
    } else {
        ((qx * dx + qy * dy) / length).clamp(0.0, 1.0)
    };
    (qx - along * dx).hypot(qy - along * dy)
}

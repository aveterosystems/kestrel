//! One filled piece of a zone, ready to be asked what it touches. Planes have tens of thousands of
//! edges, so they are kept in bands across the piece.

use ecad_model::{Nm, Point, Rect};

use crate::solid::{Solid, edges, inside, meet, nearest_on_line};

#[derive(Debug)]
pub(crate) struct Pour {
    pub bounds: Rect,
    /// The first corner of the outline.
    pub start: Point,
    /// The height of a band.
    pitch: Nm,
    /// Where each band begins in `edges`, and where the last one ends.
    bands: Vec<u32>,
    /// Every edge once for each band it crosses, from left to right within a band.
    edges: Vec<(Point, Point)>,
}

impl Pour {
    /// `None` when the outline has no area.
    pub fn new(outline: &[Point]) -> Option<Self> {
        const EDGES_IN_BAND: usize = 16;
        let &start = outline.first()?;
        let bounds = Rect::around(outline.iter().copied());
        let height = bounds.max.y - bounds.min.y;
        if outline.len() < 3 || height == 0 {
            return None;
        }
        let count = (outline.len() / EDGES_IN_BAND).clamp(1, 4096) as Nm;
        let mut pour = Self {
            bounds,
            start,
            pitch: height / count + 1,
            bands: Vec::new(),
            edges: Vec::new(),
        };
        let mut placed: Vec<(u32, Point, Point)> = Vec::with_capacity(outline.len() * 2);
        for (a, b) in edges(outline) {
            let (first, last) = (pour.band(a.y.min(b.y)), pour.band(a.y.max(b.y)));
            placed.extend((first..=last).map(|band| (band as u32, a, b)));
        }
        placed.sort_unstable_by_key(|&(band, a, b)| (band, a.x.min(b.x)));
        pour.bands = (0..=count as u32)
            .map(|band| placed.partition_point(|&(b, ..)| b < band) as u32)
            .collect();
        pour.edges = placed.into_iter().map(|(_, a, b)| (a, b)).collect();
        Some(pour)
    }

    fn band(&self, y: Nm) -> usize {
        (y.clamp(self.bounds.min.y, self.bounds.max.y) - self.bounds.min.y).div_euclid(self.pitch) as usize
    }

    fn in_band(&self, band: usize) -> &[(Point, Point)] {
        &self.edges[self.bands[band] as usize..self.bands[band + 1] as usize]
    }

    /// The edges that may pass through an area. Some come more than once.
    fn near(&self, area: Rect) -> impl Iterator<Item = (Point, Point)> + '_ {
        (self.band(area.min.y)..=self.band(area.max.y))
            .flat_map(move |band| {
                self.in_band(band)
                    .iter()
                    .take_while(move |(a, b)| a.x.min(b.x) <= area.max.x)
            })
            .copied()
            .filter(move |&(a, b)| Rect::around([a, b]).intersects(&area))
    }

    /// Whether a point is on the copper, edge excluded.
    fn holds(&self, p: Point) -> bool {
        self.bounds.contains(p) && inside(p, self.in_band(self.band(p.y)).iter().copied())
    }

    pub fn touches(&self, solid: &Solid) -> bool {
        self.bounds.intersects(&solid.bounds)
            && (solid.core.start().is_some_and(|p| self.holds(p))
                || solid.core.holds(self.start)
                || self.near(solid.bounds).any(|(a, b)| solid.touches_line(a, b)))
    }

    pub fn touches_pour(&self, other: &Self) -> bool {
        if !self.bounds.intersects(&other.bounds) {
            return false;
        }
        if self.holds(other.start) || other.holds(self.start) {
            return true;
        }
        let (small, large) = if self.edges.len() < other.edges.len() {
            (self, other)
        } else {
            (other, self)
        };
        small
            .near(large.bounds)
            .any(|(a, b)| large.near(Rect::around([a, b])).any(|(c, d)| meet(a, b, c, d)))
    }

    /// The place on the outline nearest to a point.
    pub fn nearest(&self, p: Point) -> Point {
        let mut best = (p.distance(self.start), self.start);
        let middle = self.band(p.y) as i64;
        let last = self.bands.len() as i64 - 2;
        for away in 0..=last {
            // Bands this far off cannot hold anything nearer than the closest side of them.
            if ((away - 1) * self.pitch) as f64 > best.0 {
                break;
            }
            for band in [middle - away, middle + away] {
                if !(0..=last).contains(&band) {
                    continue;
                }
                for &(a, b) in self.in_band(band as usize) {
                    if (a.x.min(b.x) - p.x) as f64 > best.0 {
                        break;
                    }
                    let at = nearest_on_line(p, a, b);
                    let distance = p.distance(at);
                    if distance < best.0 {
                        best = (distance, at);
                    }
                }
            }
        }
        best.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A comb with many teeth, open at the bottom.
    fn comb(teeth: i64) -> Vec<Point> {
        let mut ring = vec![Point::new(teeth * 200, -1000), Point::new(0, -1000)];
        for tooth in 0..teeth {
            let x = tooth * 200;
            ring.extend([(x, 5000), (x + 100, 5000), (x + 100, 0), (x + 200, 0)].map(|(x, y)| Point::new(x, y)));
        }
        ring
    }

    #[test]
    fn bands_find_what_a_look_at_every_edge_finds() {
        let ring = comb(200);
        let pour = Pour::new(&ring).unwrap();
        assert!(pour.bands.len() > 10);
        for i in 0..2000 {
            let p = Point::new((i * 7919) % 42000 - 1000, (i * 104729) % 8000 - 2000);
            assert_eq!(pour.holds(p), inside(p, edges(&ring)), "{p:?}");
            let disc = Solid::disc(p, 30.0);
            let near = edges(&ring).any(|(a, b)| disc.touches_line(a, b));
            assert_eq!(pour.touches(&disc), near || inside(p, edges(&ring)), "{p:?}");
            let nearest = edges(&ring)
                .map(|(a, b)| p.distance(nearest_on_line(p, a, b)))
                .fold(f64::MAX, f64::min);
            assert_eq!(p.distance(pour.nearest(p)), nearest, "{p:?}");
        }
    }

    #[test]
    fn pieces_join_where_they_share_an_edge_or_a_corner() {
        let square = |x: i64, y: i64| {
            let ring = [(0, 0), (100, 0), (100, 100), (0, 100)].map(|(a, b)| Point::new(a + x, b + y));
            Pour::new(&ring).unwrap()
        };
        let middle = square(0, 0);
        assert!(middle.touches_pour(&square(100, 0)));
        assert!(middle.touches_pour(&square(100, 100)));
        assert!(!middle.touches_pour(&square(101, 0)));
        // One within the other, with no edge in common.
        let small = Pour::new(&[(40, 40), (60, 40), (50, 60)].map(|(x, y)| Point::new(x, y))).unwrap();
        assert!(middle.touches_pour(&small) && small.touches_pour(&middle));
        assert!(middle.touches(&Solid::disc(Point::new(50, 50), 1000.0)));
    }
}

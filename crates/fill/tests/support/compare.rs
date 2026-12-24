//! How far two fills of an area are apart.

use std::collections::HashMap;

use clipper2_rust::{ClipType, Clipper64, FillRule, Path64, Paths64, Point64};
use ecad_model::{Nm, Point, ZoneFill};

pub fn paths<'a>(fills: impl IntoIterator<Item = &'a ZoneFill>) -> Paths64 {
    let path = |f: &ZoneFill| -> Path64 { f.outline.iter().map(|p| Point64::new(p.x, p.y)).collect() };
    fills.into_iter().map(path).collect()
}

pub fn combine(how: ClipType, a: &Paths64, b: &Paths64) -> Paths64 {
    let mut clipper = Clipper64::new();
    clipper.add_subject(a);
    clipper.add_clip(b);
    let mut out = Paths64::new();
    clipper.execute(how, FillRule::NonZero, &mut out, None);
    out
}

pub fn area(paths: &Paths64) -> f64 {
    paths.iter().map(clipper2_rust::area).sum::<f64>().abs()
}

/// In square nanometres and nanometres.
#[derive(Clone, Copy, Debug, Default)]
pub struct Difference {
    /// What KiCad filled.
    pub theirs: f64,
    pub ours: f64,
    /// In one of them but not in the other.
    pub apart: f64,
    /// The furthest that a corner of one outline is from the other outline, and which.
    pub distance: f64,
    pub at: Point,
}

pub fn difference(ours: &Paths64, theirs: &Paths64) -> Difference {
    let nothing = Paths64::new();
    let (ours, theirs) = [ours, theirs].map(|p| combine(ClipType::Union, p, &nothing)).into();
    let apart = combine(ClipType::Xor, &ours, &theirs);
    let (distance, at) = furthest(&ours, &theirs).max_by_distance(furthest(&theirs, &ours));
    Difference {
        theirs: area(&theirs),
        ours: area(&ours),
        apart: area(&apart),
        distance,
        at,
    }
}

trait Further {
    fn max_by_distance(self, other: Self) -> Self;
}

impl Further for (f64, Point) {
    fn max_by_distance(self, other: Self) -> Self {
        if other.0 > self.0 { other } else { self }
    }
}

const CELL: Nm = 200_000;

/// The corner of `a` that is furthest from every side of `b`.
fn furthest(a: &Paths64, b: &Paths64) -> (f64, Point) {
    let sides = Sides::new(b);
    let corners = a.iter().flatten().map(|p| Point::new(p.x, p.y));
    let far = corners.map(|p| (sides.distance(p), p));
    far.fold((0.0, Point::ZERO), Further::max_by_distance)
}

pub type Side = (Point, Point);

/// The sides of some outlines, by the squares of a grid they pass through.
pub struct Sides {
    cells: HashMap<(Nm, Nm), Vec<Side>>,
    empty: bool,
}

impl Sides {
    pub fn new(paths: &Paths64) -> Self {
        let mut cells: HashMap<(Nm, Nm), Vec<Side>> = HashMap::new();
        for path in paths {
            let next = path.iter().cycle().skip(1);
            for (a, b) in path.iter().zip(next) {
                let (a, b) = (Point::new(a.x, a.y), Point::new(b.x, b.y));
                // Steps of half a square, and the squares round each, cover every square it meets.
                let steps = (a.distance(b) / (CELL / 2) as f64).ceil().max(1.0) as Nm;
                let mut last = None;
                for n in 0..=steps {
                    let at = Point::new(a.x + (b.x - a.x) * n / steps, a.y + (b.y - a.y) * n / steps);
                    let cell = (at.x.div_euclid(CELL), at.y.div_euclid(CELL));
                    if last != Some(cell) {
                        cells.entry(cell).or_default().push((a, b));
                        last = Some(cell);
                    }
                }
            }
        }
        Self {
            empty: cells.is_empty(),
            cells,
        }
    }

    /// To the nearest side, looked for up to 10 mm away.
    pub fn distance(&self, p: Point) -> f64 {
        const MOST: Nm = 50;
        let far = (MOST * CELL) as f64;
        if self.empty {
            return far;
        }
        let (x, y) = (p.x.div_euclid(CELL), p.y.div_euclid(CELL));
        let mut best = far;
        for ring in 0..=MOST {
            // Sides may cut a corner of a square without being listed in it, hence one more ring.
            if best < ((ring - 2) * CELL) as f64 {
                break;
            }
            let edge = |d: Nm| if d.abs() == ring { 1 } else { (2 * ring).max(1) };
            for dx in -ring..=ring {
                for dy in (-ring..=ring).step_by(edge(dx) as usize) {
                    for &(a, b) in self.cells.get(&(x + dx, y + dy)).into_iter().flatten() {
                        best = best.min(to_side(p, a, b));
                    }
                }
            }
        }
        best
    }
}

pub fn to_side(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let (qx, qy) = ((p.x - a.x) as f64, (p.y - a.y) as f64);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        ((qx * dx + qy * dy) / length).clamp(0.0, 1.0)
    };
    (qx - t * dx).hypot(qy - t * dy)
}

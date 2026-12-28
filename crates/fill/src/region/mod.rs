//! Areas of copper, and what can be done with them: join, cut, grow and shrink.
//!
//! This is the only place that knows which polygon library does the work.
//!
//! - `offset`: growing and shrinking
//! - `pieces`: which holes belong to which outline, and cutting holes open for the file
//! - `bridges`: joining corners that almost touch
//! - `smooth`: chamfers and fillets
//! - `locate`: whether a point is on the copper
//! - `libraries`: the test that picked the library

mod bridges;
#[cfg(test)]
mod libraries;
mod locate;
mod offset;
mod pieces;
mod smooth;
#[cfg(test)]
mod tests;

pub(crate) use locate::Locator;
pub(crate) use offset::Corner;
pub(crate) use pieces::{Piece, cut_open};

use clipper2_rust::{ClipType, Clipper64, FillRule, Path64, Paths64, Point64, ramer_douglas_peucker_paths};
use ecad_model::{Nm, Point, Rect};

use crate::outline::Ring;

/// Closed lines that do not cross. Outlines have a positive area and holes a negative one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Region {
    pub rings: Vec<Ring>,
}

/// Twice the area, from the first point so that large coordinates do not cost precision.
fn doubled_area(ring: &[Point]) -> f64 {
    let Some(&first) = ring.first() else { return 0.0 };
    let sides = ring.windows(2).map(|w| (w[0] - first, w[1] - first));
    sides
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum()
}

/// The area inside a ring, below zero for a hole.
pub(crate) fn ring_area(ring: &[Point]) -> f64 {
    doubled_area(ring) / 2.0
}

/// Shapes that may overlap, all turned the same way so that they add up.
pub(crate) fn turned_out(rings: impl IntoIterator<Item = Ring>) -> Vec<Ring> {
    let mut rings: Vec<Ring> = rings.into_iter().filter(|r| r.len() > 2).collect();
    for ring in &mut rings {
        if doubled_area(ring) < 0.0 {
            ring.reverse();
        }
    }
    rings
}

fn to_paths(rings: &[Ring]) -> Paths64 {
    let path = |r: &Ring| -> Path64 { r.iter().map(|p| Point64::new(p.x, p.y)).collect() };
    rings.iter().map(path).collect()
}

fn from_paths(paths: Paths64) -> Region {
    let ring = |p: Path64| p.into_iter().map(|p| Point::new(p.x, p.y)).collect();
    Region {
        rings: paths.into_iter().map(ring).collect(),
    }
}

fn combine(how: ClipType, a: &[Ring], b: &[Ring]) -> Region {
    let mut clipper = Clipper64::new();
    clipper.add_subject(&to_paths(a));
    clipper.add_clip(&to_paths(b));
    let mut paths = Paths64::new();
    clipper.execute(how, FillRule::NonZero, &mut paths, None);
    from_paths(paths)
}

impl Region {
    /// Everything inside any of these rings, which must all be turned out.
    pub fn union(rings: &[Ring]) -> Self {
        combine(ClipType::Union, rings, &[])
    }

    /// What is inside an odd number of these rings.
    pub fn alternating(rings: &[Ring]) -> Self {
        let mut clipper = Clipper64::new();
        clipper.add_subject(&to_paths(rings));
        let mut paths = Paths64::new();
        clipper.execute(ClipType::Union, FillRule::EvenOdd, &mut paths, None);
        from_paths(paths)
    }

    /// With fewer corners, so that no line is further than `stray` from where it was.
    pub fn simpler(&self, stray: Nm) -> Self {
        from_paths(ramer_douglas_peucker_paths(&to_paths(&self.rings), stray as f64))
    }

    pub fn is_empty(&self) -> bool {
        self.rings.is_empty()
    }

    pub fn area(&self) -> f64 {
        self.rings.iter().map(|r| ring_area(r)).sum()
    }

    pub fn bounds(&self) -> Rect {
        Rect::around(self.rings.iter().flatten().copied())
    }

    pub fn with(&self, other: &Self) -> Self {
        if other.is_empty() {
            return self.clone();
        }
        combine(ClipType::Union, &self.rings, &other.rings)
    }

    /// What is left after `holes` are cut out. They may overlap each other.
    pub fn without(&self, holes: &[Ring]) -> Self {
        if holes.is_empty() || self.is_empty() {
            return self.clone();
        }
        combine(ClipType::Difference, &self.rings, holes)
    }

    /// Without outlines smaller than `size` in both directions.
    pub fn without_specks(mut self, size: Nm) -> Self {
        let extent = |r: &Ring| Rect::around(r.iter().copied());
        let is_speck = |r: &Rect| (r.max.x - r.min.x).max(r.max.y - r.min.y) < size;
        let outlines = self.rings.iter().filter(|r| ring_area(r) >= 0.0).map(extent);
        let specks: Vec<Rect> = outlines.filter(is_speck).collect();
        if !specks.is_empty() {
            let inside = |s: &Rect, r: &Rect| s.contains(r.min) && s.contains(r.max);
            self.rings.retain(|ring| {
                let r = extent(ring);
                // The holes of a speck go with it.
                !is_speck(&r) || !specks.iter().any(|s| inside(s, &r))
            });
        }
        self
    }

    pub fn within(&self, other: &Self) -> Self {
        combine(ClipType::Intersection, &self.rings, &other.rings)
    }
}

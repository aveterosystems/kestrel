//! Closed outlines from loose lines, arcs and curves, as board edges and courtyards are drawn.
//!
//! Ported from `doConvertOutlineToPolygon` in KiCad's `pcbnew/convert_shape_list_to_polygon.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::{HashSet, VecDeque};

use ecad_model::{Fill, Nm, Placement, Point, Rect, Shape, ShapeKind, needless};

use super::distance::crossing;
use super::items::drawing;
use super::{Area, Core, Part};

/// How far the lines that stand in for an arc may be from it.
const CURVE: Nm = 5_000;

/// What a list of drawings encloses.
#[derive(Clone, Debug, Default)]
pub struct Rings {
    pub rings: Vec<Vec<Point>>,
    pub faults: Vec<RingFault>,
}

/// Why drawings do not make clean outlines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingFault {
    pub kind: RingFaultKind,
    pub at: Point,
    /// Places in the list of drawings. They are the same when one drawing stands alone.
    pub shapes: (usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingFaultKind {
    /// A gap, so that nothing is enclosed.
    Open,
    /// The outline crosses itself or another.
    Crossing,
}

/// A ring with the drawing each of its sides came from.
#[derive(Default)]
struct Ring {
    points: Vec<Point>,
    owners: Vec<usize>,
}

impl Ring {
    fn extend(&mut self, points: impl IntoIterator<Item = Point>, owner: usize) {
        for p in points {
            // Where two drawings meet, the side that starts there is the later one's.
            if self.points.last() == Some(&p) {
                self.points.pop();
                self.owners.pop();
            }
            self.points.push(p);
            self.owners.push(owner);
        }
    }
}

/// An open drawing as points from one end to the other.
struct Path {
    points: Vec<Point>,
    owner: usize,
    used: bool,
}

impl Path {
    fn ends(&self) -> [Point; 2] {
        let first = self.points.first().copied().unwrap_or_default();
        [first, self.points.last().copied().unwrap_or(first)]
    }
}

/// Joins drawings whose ends are within `gap` of each other.
pub fn close(shapes: &[(&Shape, Placement)], gap: Nm) -> Rings {
    let mut closed: Vec<Ring> = Vec::new();
    let mut paths: Vec<Path> = Vec::new();
    for (owner, (shape, place)) in shapes.iter().enumerate() {
        match &shape.kind {
            ShapeKind::Line { .. } | ShapeKind::Arc(_) | ShapeKind::Bezier(_) => paths.push(Path {
                points: points_of(&drawing(shape, place)),
                owner,
                used: false,
            }),
            ShapeKind::Polygon(rings) => closed.extend(rings.iter().map(|ring| {
                let mut placed = Ring::default();
                placed.extend(ring.iter().map(|&p| place.apply(p)), owner);
                placed
            })),
            ShapeKind::Circle { .. } | ShapeKind::Rect { .. } => {
                let mut hollow = (*shape).clone();
                hollow.fill = Fill::None;
                let mut ring = Ring::default();
                ring.extend(points_of(&drawing(&hollow, place)), owner);
                closed.push(ring);
            }
        }
    }
    let mut needless = needless(paths.iter().map(|path| &*path.points), gap.max(1)).into_iter();
    paths.retain(|_| needless.next() != Some(true));
    let (rings, mut faults) = chain(&mut paths, gap);
    closed.extend(rings);
    for ring in &mut closed {
        while ring.points.len() > 1 && ring.points.first() == ring.points.last() {
            ring.points.pop();
            ring.owners.pop();
        }
    }
    closed.retain(|r| r.points.len() > 2);
    faults.extend(crossings(&closed));
    Rings {
        rings: closed.into_iter().map(|r| r.points).collect(),
        faults,
    }
}

/// The middle line of parts that follow each other.
fn points_of(parts: &[Part]) -> Vec<Point> {
    let points = parts.iter().flat_map(|part| match &part.core {
        Core::Point(p) => vec![*p],
        Core::Line(a, b) => vec![*a, *b],
        Core::Arc(arc, _) => arc.flatten(CURVE),
        Core::Area(area) => area.rings().concat(),
    });
    points.collect()
}

/// Open drawings that follow each other.
struct Run {
    /// Which paths, and whether each is taken from its end to its start.
    paths: VecDeque<(usize, bool)>,
    front: Point,
    back: Point,
}

/// Makes rings of open drawings, and tells where that fails.
fn chain(paths: &mut [Path], gap: Nm) -> (Vec<Ring>, Vec<RingFault>) {
    let ends = Ends::new(paths);
    let (mut rings, mut faults) = (Vec::new(), Vec::new());
    let mut reported = HashSet::new();
    for first in 0..paths.len() {
        if std::mem::replace(&mut paths[first].used, true) {
            continue;
        }
        let [front, back] = paths[first].ends();
        let mut run = Run {
            paths: [(first, false)].into(),
            front,
            back,
        };
        let is_closed = |run: &Run| run.front.distance(run.back) <= gap as f64;
        while let Some((next, reversed)) = ends.next(run.back, gap, paths) {
            run.back = paths[next].ends()[if reversed { 0 } else { 1 }];
            run.paths.push_back((next, reversed));
        }
        while !is_closed(&run)
            && let Some((next, reversed)) = ends.next(run.front, gap, paths)
        {
            // Seen from the front, a path that leads away from it is the wrong way round.
            run.front = paths[next].ends()[if reversed { 0 } else { 1 }];
            run.paths.push_front((next, !reversed));
        }
        if is_closed(&run) {
            rings.push(joined(paths, &run));
            continue;
        }
        for at in [run.front, run.back] {
            let pair = ends.nearest_two(at);
            if reported.insert(pair) {
                faults.push(open_fault(paths, pair, at));
            }
        }
    }
    (rings, faults)
}

fn joined(paths: &[Path], run: &Run) -> Ring {
    let mut ring = Ring::default();
    for &(n, reversed) in &run.paths {
        let points = paths[n].points.iter().copied();
        match reversed {
            true => ring.extend(points.rev(), paths[n].owner),
            false => ring.extend(points, paths[n].owner),
        }
    }
    ring
}

fn open_fault(paths: &[Path], (a, b): (usize, usize), at: Point) -> RingFault {
    let nearest = |p: Point, of: &Path| {
        let [start, end] = of.ends();
        if p.distance(start) <= p.distance(end) {
            start
        } else {
            end
        }
    };
    let at = match a == b {
        true => at,
        false => {
            let (from, to) = (nearest(at, &paths[a]), nearest(at, &paths[b]));
            Point::new((from.x + to.x) / 2, (from.y + to.y) / 2)
        }
    };
    RingFault {
        kind: RingFaultKind::Open,
        at,
        shapes: (paths[a].owner, paths[b].owner),
    }
}

/// The ends of all paths from left to right, with the path of each and whether it is its last.
struct Ends(Vec<(Point, usize, bool)>);

impl Ends {
    fn new(paths: &[Path]) -> Self {
        let both = |(n, path): (usize, &Path)| {
            let [start, end] = path.ends();
            [(start, n, false), (end, n, true)]
        };
        let mut ends: Vec<_> = paths.iter().enumerate().flat_map(both).collect();
        ends.sort();
        Self(ends)
    }

    /// The nearest path within `gap` that no run has yet. It is marked as used.
    fn next(&self, at: Point, gap: Nm, paths: &mut [Path]) -> Option<(usize, bool)> {
        let from = self.0.partition_point(|(p, ..)| p.x < at.x - gap);
        let near = self.0[from..].iter().take_while(|(p, ..)| p.x <= at.x + gap);
        let free = near.filter(|(p, n, _)| p.distance(at) <= gap as f64 && !paths[*n].used);
        let &(_, n, reversed) = free.min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)))?;
        paths[n].used = true;
        Some((n, reversed))
    }

    /// The path that ends nearest to `at`, and the nearest other one if there is one.
    fn nearest_two(&self, at: Point) -> (usize, usize) {
        let nearest = |but: Option<usize>| {
            let others = self.0.iter().filter(|(_, n, _)| Some(*n) != but);
            others
                .min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)))
                .map(|(_, n, _)| *n)
        };
        let first = nearest(None).unwrap_or(0);
        let second = nearest(Some(first)).unwrap_or(first);
        (first.min(second), first.max(second))
    }
}

/// Where sides of the rings cross each other.
fn crossings(rings: &[Ring]) -> Vec<RingFault> {
    let owners: Vec<usize> = rings.iter().flat_map(|r| r.owners.iter().copied()).collect();
    let area = Area::new(rings.iter().map(|r| r.points.clone()).collect());
    let mut faults = Vec::new();
    for (n, &side) in area.sides().iter().enumerate() {
        let bounds = Rect::around([side.0, side.1]);
        area.visit(
            |r| r.intersects(&bounds),
            |other, &with| {
                if other > n
                    && let Some(at) = crossing(side, with)
                {
                    let shapes = (owners[n], owners[other]);
                    let kind = RingFaultKind::Crossing;
                    faults.push(RingFault { kind, at, shapes });
                }
            },
        );
    }
    faults
}

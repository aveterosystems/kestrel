//! The way a wire takes from one place to another, clear of what it must not touch.

use std::collections::HashSet;

use ecad_model::*;

use super::drag::Corners;
use super::index::Wiring;
use super::maze::search;
use super::stretch::is_square;
use crate::schematic::contacts::{is_inside, pin_places};
use crate::schematic::work::Work;

/// How far apart wires run side by side, which is KiCad's usual grid.
pub(super) const STEP: Nm = 1_270_000;
/// How many places side by side are tried for a wire.
const TRIES: Nm = 40;
/// What it costs to join something that must not be joined.
pub(super) const JOINED: usize = 1000;

/// Ways to go from one place to another, the best first.
#[derive(Clone, Debug)]
pub(super) struct Course {
    ways: Vec<Vec<Point>>,
}

impl Course {
    /// Ways from `a` to `b` that leave `a` level or upright. At a pin a wire goes straight on for a step before
    /// it turns.
    pub fn between(a: Point, b: Point, is_level: bool, to_pin: bool) -> Self {
        let mut ways = Vec::new();
        if a.x == b.x || a.y == b.y {
            ways.push(vec![a, b]);
        }
        for level in [is_level, !is_level] {
            // As if it left level, with the other ways turned over.
            let turned = |p: Point| if level { p } else { Point::new(p.y, p.x) };
            let (from, to) = (turned(a), turned(b));
            let back = if from.x < to.x { -STEP } else { STEP };
            let between = |k: &Nm| (from.x - (to.x + back * k)) * back.signum() > 0;
            let steps = (1..TRIES).filter(between).map(|k| to.x + back * k);
            let corner = std::iter::once(to.x);
            let inside: Vec<Nm> = if to_pin {
                steps.chain(corner).collect()
            } else {
                corner.chain(steps).collect()
            };
            let around = (1..TRIES / 4).flat_map(|k| [to.x - back * k, from.x + back * k]);
            for x in inside.into_iter().chain(around) {
                let way = [from, Point::new(x, from.y), Point::new(x, to.y), to];
                ways.push(way.map(turned).to_vec());
            }
        }
        ways.iter_mut().for_each(Vec::dedup);
        Self { ways }
    }
}

/// Finds and lays wires on a sheet.
pub(super) struct Router<'r, 'w> {
    pub wiring: &'r mut Wiring<'w>,
    pub corners: Corners,
    bodies: Vec<Rect>,
}

impl<'r, 'w> Router<'r, 'w> {
    pub fn new(wiring: &'r mut Wiring<'w>, corners: Corners) -> Self {
        Self {
            bodies: bodies(wiring.work),
            wiring,
            corners,
        }
    }

    /// The way of a course that touches the least it should not. `own` are the numbers of things it may touch.
    pub fn best(&self, course: &Course, own: &HashSet<u32>) -> Vec<Point> {
        let first = course.ways.first().cloned().unwrap_or_default();
        if self.corners == Corners::Free {
            return [first.first(), first.last()].into_iter().flatten().copied().collect();
        }
        let mut best = (usize::MAX, first);
        for way in &course.ways {
            let cost = self.cost(way, own);
            if cost < best.0 {
                best = (cost, way.clone());
            }
            if cost == 0 {
                break;
            }
        }
        if best.0 >= JOINED
            && let (Some(&a), Some(&b)) = (best.1.first(), best.1.last())
            && let Some(way) = search(self, a, b, own)
        {
            return way;
        }
        best.1
    }

    /// How bad a way is. Joining something that it must not join is worse than running over any part.
    pub fn cost(&self, way: &[Point], own: &HashSet<u32>) -> usize {
        let (first, last) = (way.first(), way.last());
        let is_end = |p: &Point| Some(p) == first || Some(p) == last;
        let mut joined = HashSet::new();
        let mut over = 0;
        for leg in way.windows(2) {
            let foreign = |p: &Point| !is_end(p) && self.is_foreign(*p, own);
            joined.extend(self.wiring.contacts.along(leg[0], leg[1]).into_iter().filter(foreign));
            over += self.bodies.iter().filter(|b| crosses(b, leg[0], leg[1])).count();
        }
        let corners = way.iter().filter(|p| !is_end(p));
        joined.extend(corners.filter(|p| self.is_bad_corner(**p, own)));
        joined.len() * JOINED + over
    }

    /// Whether something stands at a place that a way must not touch.
    pub fn is_foreign(&self, place: Point, own: &HashSet<u32>) -> bool {
        self.wiring.contacts.at(place).iter().any(|c| !own.contains(&c.src))
    }

    pub fn is_bad_corner(&self, place: Point, own: &HashSet<u32>) -> bool {
        let through: Vec<&Wire> = (self.wiring.through(place).into_iter())
            .map(|n| self.wiring.wire(n))
            .collect();
        let is_foreign = |w: &Wire| !w.src.is_some_and(|src| own.contains(&src));
        // Where two wires cross, a corner that lies on both would go unseen.
        let passes = |w: &Wire| is_inside(w, place);
        let is_crossing = |w: &Wire| passes(w) && through.iter().any(|o| passes(o) && is_square(o, w));
        through.iter().any(|w| is_foreign(w) || is_crossing(w))
    }

    pub fn bodies(&self) -> &[Rect] {
        &self.bodies
    }

    /// Whether something else would be joined at the end of a way.
    pub fn is_taken(&self, place: Point, own: &HashSet<u32>) -> bool {
        let through = self.wiring.through(place).into_iter();
        let mut srcs = through.map(|n| self.wiring.wire(n).src.unwrap_or(u32::MAX));
        let contacts = self.wiring.contacts.at(place);
        srcs.any(|src| !own.contains(&src)) || contacts.iter().any(|c| !own.contains(&c.src))
    }

    /// Lays wires along a way, copies of the wire `n`, and returns their numbers.
    pub fn lay_pieces(&mut self, way: &[Point], n: usize) -> Vec<u32> {
        let legs = way.windows(2).map(|leg| self.wiring.add_piece(n, leg[0], leg[1]));
        let legs: Vec<usize> = legs.collect();
        legs.iter().filter_map(|&n| self.wiring.wire(n).src).collect()
    }

    /// Lays new wires along a way.
    pub fn lay_new(&mut self, way: &[Point], like: Wire) -> Vec<u32> {
        let mut laid = Vec::new();
        for leg in way.windows(2) {
            let src = self.wiring.work.new_source();
            let (start, end) = (leg[0], leg[1]);
            self.wiring.add_wire(Wire {
                start,
                end,
                src,
                ..like.clone()
            });
            laid.extend(src);
        }
        laid
    }
}

/// Around the drawing of each symbol, without its pins, and each child sheet.
fn bodies(work: &Work) -> Vec<Rect> {
    let of_symbol = |s: &Symbol| {
        let def = s.def.and_then(|d| work.library.get(d))?;
        let units = def
            .units
            .iter()
            .filter(|u| [0, s.unit].contains(&u.unit) && [0, s.body].contains(&u.body));
        let mut body = Rect::EMPTY;
        for shape in units.flat_map(|u| &u.shapes) {
            let mut kind = shape.kind.clone();
            kind.each_point(|p| body.add(s.apply(*p)));
            if let ShapeKind::Circle { centre, radius } = shape.kind {
                let reach = Point::new(radius, radius);
                [centre - reach, centre + reach]
                    .into_iter()
                    .for_each(|p| body.add(s.apply(p)));
            }
        }
        // A symbol that is only lines, such as a power symbol, is no wider than its pin.
        (!body.is_empty() && !pin_places(&work.library, s).is_empty()).then_some(body)
    };
    let of_child = |c: &ChildSheet| Rect::around([c.at, c.at + Point::new(c.size.0, c.size.1)]);
    let symbols = work.symbols.iter().filter_map(of_symbol);
    symbols.chain(work.children.iter().map(of_child)).collect()
}

/// Whether a level or upright line runs through the inside of a box.
fn crosses(body: &Rect, a: Point, b: Point) -> bool {
    let line = Rect::around([a, b]);
    line.min.x < body.max.x && line.max.x > body.min.x && line.min.y < body.max.y && line.max.y > body.min.y
}

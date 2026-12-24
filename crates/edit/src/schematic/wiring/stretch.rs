//! Wires whose ends are pulled along.

use std::collections::HashSet;

use ecad_model::*;

use super::drag::Corners;
use super::index::Wiring;
use super::route::{Course, JOINED, Router};
use crate::schematic::contacts::{Kind, is_inside, is_on};
use crate::schematic::item::Picked;

/// A wire that is pulled at one end or both, and where they go.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stretched {
    /// Its place among the wires.
    pub wire: usize,
    pub start: Option<Point>,
    pub end: Option<Point>,
}

/// What stands at the end of a wire that is not pulled.
enum Far {
    /// Something that has to stay.
    Held { on_pin: bool },
    /// Nothing, or only labels.
    Loose,
    /// A wire at a right angle, which can get longer or shorter.
    Corner(usize),
}

/// Lays every pulled wire anew, and returns the numbers of all wires that changed.
pub(super) fn stretch(
    before: &Wiring,
    router: &mut Router,
    mut stretched: Vec<Stretched>,
    picked: &Picked,
) -> HashSet<u32> {
    let mut touched = HashSet::new();
    for s in &stretched {
        router.wiring.remove_wire(s.wire);
    }
    // Those that are farthest in the direction they are pulled go first, so that wires side by side bend one
    // inside the other.
    stretched.sort_by_key(|s| {
        let (from, to) = s.pull(before);
        let way = to - from;
        (-(from.x * way.x.signum() + from.y * way.y.signum()), s.wire)
    });
    let mut done = HashSet::new();
    for s in &stretched {
        if !done.insert(s.wire) {
            continue;
        }
        let mut job = Job {
            before,
            router,
            stretched: &stretched,
            picked,
            done: &mut done,
        };
        touched.extend(job.lay(*s));
    }
    touched
}

impl Stretched {
    /// Where the end that is pulled was and is, or the first of the two.
    fn pull(&self, before: &Wiring) -> (Point, Point) {
        let wire = before.wire(self.wire);
        match (self.start, self.end) {
            (Some(to), _) => (wire.start, to),
            (None, Some(to)) => (wire.end, to),
            (None, None) => (wire.start, wire.start),
        }
    }
}

struct Job<'j, 'r, 'w, 'b> {
    /// The sheet as it was, with wires at the same places in the list.
    before: &'j Wiring<'b>,
    router: &'j mut Router<'r, 'w>,
    stretched: &'j [Stretched],
    picked: &'j Picked,
    /// Wires that have their way already.
    done: &'j mut HashSet<usize>,
}

impl Job<'_, '_, '_, '_> {
    fn lay(&mut self, s: Stretched) -> Vec<u32> {
        let wire = self.before.wire(s.wire).clone();
        let labels = self.labels_on(&wire);
        let is_level = (wire.end.x - wire.start.x).abs() >= (wire.end.y - wire.start.y).abs();
        let is_slanted = wire.start.x != wire.end.x && wire.start.y != wire.end.y;
        let own: HashSet<u32> = labels.iter().copied().collect();
        let (from, to) = s.pull(self.before);
        let way = match (s.start, s.end) {
            (Some(start), Some(end)) if is_slanted => vec![start, end],
            (Some(start), Some(end))
                if start - wire.start == end - wire.end && self.router.cost(&[start, end], &own) < JOINED =>
            {
                vec![start, end]
            }
            (Some(start), Some(end)) => self.router.best(&Course::between(start, end, is_level, false), &own),
            _ => {
                let far = if from == wire.start { wire.end } else { wire.start };
                if is_slanted || self.router.corners == Corners::Free {
                    vec![to, far]
                } else {
                    match self.far(s.wire, &wire, far) {
                        Far::Corner(next) => return self.lay_corner(s, next, far, labels),
                        Far::Loose => self.loose_way(from, to, far, is_level, own),
                        Far::Held { on_pin } => self.router.best(&Course::between(to, far, is_level, on_pin), &own),
                    }
                }
            }
        };
        self.put(s, way, &labels)
    }

    /// Lays a wire along a way, which begins at the end that is pulled.
    fn put(&mut self, s: Stretched, mut way: Vec<Point>, labels: &[u32]) -> Vec<u32> {
        if let [only] = way[..] {
            // Both ends came together. The wire has no length any more, and tidying takes it out.
            way.push(only);
        }
        if s.start.is_none() {
            way.reverse();
        }
        self.bring_labels(labels, &way);
        let wiring = &mut *self.router.wiring;
        // The first piece is still the wire that was there.
        let mut touched: Vec<u32> = wiring.wire(s.wire).src.into_iter().collect();
        let mut like = wiring.wire(s.wire).clone();
        (like.start, like.end) = (way[0], way[1]);
        let n = wiring.add_wire(like);
        touched.extend(self.router.lay_pieces(&way[1..], n));
        touched
    }

    /// The labels on a wire that are not pulled along at one of its ends.
    fn labels_on(&self, wire: &Wire) -> Vec<u32> {
        let labels = self.before.work.labels.iter();
        labels.filter(|l| is_inside(wire, l.at)).filter_map(|l| l.src).collect()
    }

    /// Puts labels that would be left beside the wire back on it.
    fn bring_labels(&mut self, labels: &[u32], way: &[Point]) {
        for &src in labels {
            let work = &*self.router.wiring.work;
            let Some(at) = work.labels.iter().find(|l| l.src == Some(src)).map(|l| l.at) else {
                continue;
            };
            if way.windows(2).any(|leg| is_on(leg[0], leg[1], at)) {
                continue;
            }
            let nearest = way.windows(2).map(|leg| nearest_on(leg[0], leg[1], at));
            if let Some(to) = nearest.min_by_key(|p| (p.distance(at) as Nm, *p)) {
                self.router.wiring.shift_label(src, to - at);
            }
        }
    }

    /// What stands at an end that is not pulled.
    fn far(&self, n: usize, wire: &Wire, far: Point) -> Far {
        let (mut corner, mut count, mut has_label) = (None, 0, false);
        for c in self.before.contacts.at(far) {
            match c.kind {
                Kind::Label { .. } if !self.is_fixed(c.src) => has_label = true,
                Kind::End { .. } if Some(c.src) == wire.src => {}
                Kind::End { .. } if !self.is_fixed(c.src) => {
                    corner = self.before.work.wires.iter().position(|w| w.src == Some(c.src));
                    count += 1;
                }
                kind => {
                    return Far::Held {
                        on_pin: kind == Kind::Pin,
                    };
                }
            }
        }
        let passes = self
            .before
            .through(far)
            .into_iter()
            .any(|o| o != n && is_inside(self.before.wire(o), far));
        if has_label && passes {
            return Far::Held { on_pin: false };
        }
        match corner.map(|n| (n, self.before.wire(n))) {
            None => Far::Loose,
            Some((next, other)) if count == 1 && other.kind == wire.kind && is_square(wire, other) => Far::Corner(next),
            Some(_) => Far::Held { on_pin: false },
        }
    }

    fn is_fixed(&self, src: u32) -> bool {
        self.picked.whole.contains(&src) || self.before.work.locked.contains(&src)
    }

    /// The way of a wire that leads to nothing: its other end keeps to its side, and goes along when the wire
    /// would have to turn back. It stays where neither is free.
    fn loose_way(&mut self, from: Point, to: Point, far: Point, is_level: bool, mut own: HashSet<u32>) -> Vec<Point> {
        let slid = if is_level {
            Point::new(far.x, to.y)
        } else {
            Point::new(to.x, far.y)
        };
        let along = |a: Point, b: Point| {
            if is_level {
                (b.x - a.x).signum()
            } else {
                (b.y - a.y).signum()
            }
        };
        let turns_back = along(from, far) != along(to, slid);
        let ends = self.before.contacts.at(far).iter().map(|c| c.src);
        let labels: Vec<u32> = ends
            .filter(|src| self.before.work.labels.iter().any(|l| l.src == Some(*src)))
            .collect();
        own.extend(&labels);
        let mut choices = [slid, far + (to - from)];
        if turns_back {
            choices.reverse();
        }
        let cost =
            |end: Point| self.router.cost(&[to, end], &own) + if self.router.is_taken(end, &own) { JOINED } else { 0 };
        let costs: Vec<usize> = choices.iter().map(|&end| cost(end)).collect();
        if costs.iter().all(|&cost| cost >= JOINED) {
            return self.router.best(&Course::between(to, far, is_level, false), &own);
        }
        let end = if costs[0] <= costs[1] { choices[0] } else { choices[1] };
        for src in labels {
            self.router.wiring.shift_label(src, end - far);
        }
        vec![to, end]
    }

    /// Moves a corner so that both of its wires stay level and upright, or bends the wire when that would join
    /// something else.
    fn lay_corner(&mut self, s: Stretched, next: usize, corner: Point, labels: Vec<u32>) -> Vec<u32> {
        let (_, to) = s.pull(self.before);
        let is_level = self.before.wire(s.wire).start.y == self.before.wire(s.wire).end.y;
        let pulled = self
            .stretched
            .iter()
            .find(|o| o.wire == next)
            .filter(|_| !self.done.contains(&next))
            .copied();
        let side = self.before.wire(next).clone();
        // The other wire as it is by now: its far end may have moved with another corner.
        let now = self.router.wiring.wire(next);
        let starts_here = side.start == corner;
        let other_now = if starts_here { now.end } else { now.start };
        let other = pulled
            .and_then(|p| if starts_here { p.end } else { p.start })
            .unwrap_or(other_now);
        let moved = if is_level {
            Point::new(other.x, to.y)
        } else {
            Point::new(to.x, other.y)
        };

        let mut own: HashSet<u32> = labels.iter().copied().collect();
        own.extend(side.src);
        let side_labels = self.labels_on(&side);
        own.extend(&side_labels);
        let at_corner = self
            .before
            .contacts
            .at(corner)
            .iter()
            .filter(|c| matches!(c.kind, Kind::Label { .. }));
        let corner_labels: Vec<u32> = at_corner.map(|c| c.src).collect();
        own.extend(&corner_labels);
        let can_follow =
            pulled.is_some() || !self.done.contains(&next) || !self.stretched.iter().any(|o| o.wire == next);
        let joins = self.router.cost(&[to, moved, other], &own) >= JOINED;
        if !can_follow || joins {
            let way = self.router.best(&Course::between(to, corner, is_level, false), &own);
            return self.put(s, way, &labels);
        }
        for src in corner_labels {
            self.router.wiring.shift_label(src, moved - corner);
        }
        let mut touched = self.put(s, vec![to, moved], &labels);
        if let Some(p) = pulled {
            self.done.insert(next);
            touched.extend(self.put(p, vec![other, moved], &side_labels));
        } else {
            let (start, end) = if starts_here { (moved, other) } else { (other, moved) };
            self.bring_labels(&side_labels, &[start, end]);
            self.router.wiring.set_ends(next, start, end);
            touched.extend(side.src);
        }
        touched
    }
}

/// Whether one of two wires is level and the other upright.
pub(super) fn is_square(a: &Wire, b: &Wire) -> bool {
    let level = |w: &Wire| w.start.y == w.end.y && w.start.x != w.end.x;
    let upright = |w: &Wire| w.start.x == w.end.x && w.start.y != w.end.y;
    (level(a) && upright(b)) || (upright(a) && level(b))
}

/// The place on a line that is nearest to another place.
fn nearest_on(a: Point, b: Point, p: Point) -> Point {
    let way = b - a;
    let long = way.x as f64 * way.x as f64 + way.y as f64 * way.y as f64;
    if long == 0.0 {
        return a;
    }
    let to = p - a;
    let t = ((to.x as f64 * way.x as f64 + to.y as f64 * way.y as f64) / long).clamp(0.0, 1.0);
    a + Point::new((way.x as f64 * t).round() as Nm, (way.y as f64 * t).round() as Nm)
}

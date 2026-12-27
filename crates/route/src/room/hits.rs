//! What a leg is too close to.

use ecad_model::{Arc3, Nm, Point};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Constraint, Reason};

use super::demand::width_asked;
use super::{Obstacle, Room};
use crate::clash::{Clash, ClashKind};
use crate::tool::Tool;
use crate::world::Leg;

/// Whole nanometres cannot say exactly where a slanted leg is, so a distance may lack this much.
const ROUNDING: f64 = 1.0;

/// Legs are looked at a piece at a time, as the first thing in the way is usually near.
const FIRST_PIECE: f64 = 1_000_000.0;

impl Room {
    pub(super) fn find_first(&mut self, a: Point, b: Point) -> Option<Obstacle> {
        let length = a.distance(b);
        let (mut done, mut piece, mut from) = (0.0, FIRST_PIECE, a);
        loop {
            done += piece;
            let to = if done >= length {
                b
            } else {
                part_way(a, b, done / length)
            };
            let mut first: Option<(f64, Obstacle)> = None;
            self.each_hit(from, to, |thing, at| {
                let along = a.distance(at);
                if first.is_none_or(|(least, _)| along < least) {
                    first = Some((along, Obstacle::Thing(thing)));
                }
            });
            if let Some((_, first)) = first {
                return Some(first);
            }
            if to == b {
                // What starts on the board only leaves it over its edge, which is a thing.
                let outside = self.world.is_outside(a).then_some(Obstacle::Outside(a));
                return outside.or_else(|| self.first_place(a, b));
            }
            (from, piece) = (to, piece * 2.0);
        }
    }

    /// The box of the first place where a rule of the project does not allow the leg.
    fn first_place(&self, a: Point, b: Point) -> Option<Obstacle> {
        let is_banned = self.has_bans && self.ban(a, b).is_some();
        if !is_banned && self.wrong_width(a, b).is_none() {
            return None;
        }
        let half = self.tool.half();
        let mut near = self.world.watched().near(a, b, half);
        let place = near.next().copied().unwrap_or(crate::world::box_of(a, b));
        Some(Obstacle::Place(place.min, place.max))
    }

    /// Whether nothing is in the way of an arc.
    pub fn is_arc_clear(&mut self, arc: &Arc3) -> bool {
        let world = self.world.clone();
        let bow = Outline::new(vec![Part::arc(*arc, 0.0)]);
        // The box of an arc of less than half a turn is little more than that of its ends and middle.
        let reach = self.reach + (bow.bounds.max.x - bow.bounds.min.x).max(bow.bounds.max.y - bow.bounds.min.y);
        let is_watched = world.watched().has(arc.start, arc.end, reach);
        let near = world.near(arc.start, arc.end, reach, self.layers);
        let mut near = near.collect::<Vec<_>>().into_iter();
        near.all(|thing| {
            if self.without.contains(&world.thing(thing).id) {
                return true;
            }
            let need = self.need(thing, arc.start, arc.end, is_watched);
            let body = world.thing(thing).body(world.board());
            let is_far = |outline: &Outline, need: f64| need <= 0.0 || bow.nearest(outline, need - ROUNDING).is_none();
            is_far(&body.copper, need.copper) && body.hole.as_ref().is_none_or(|hole| is_far(hole, need.hole))
        })
    }

    /// Calls `each` with everything that the leg is too close to, and the place on the leg.
    fn each_hit(&mut self, a: Point, b: Point, mut each: impl FnMut(u32, Point)) {
        let world = self.world.clone();
        let leg = Brush::new(a, b, self);
        self.looked_at += 4;
        for thing in world.near(a, b, self.reach, self.layers) {
            if let Some(at) = self.hit(&leg, thing) {
                each(thing, at);
            }
        }
    }

    /// The place on the leg where it is too close to a thing.
    fn hit(&mut self, leg: &Brush, thing: u32) -> Option<Point> {
        self.looked_at += 1;
        let id = self.world.thing(thing).id;
        if self.without.contains(&id) || self.only.as_ref().is_some_and(|only| !only.contains(&id)) {
            return None;
        }
        let need = self.need(thing, leg.from, leg.to, leg.is_watched);
        if need.copper <= 0.0 && need.hole <= 0.0 {
            return None;
        }
        let world = &*self.world;
        if leg.line.is_far(world.thing(thing).bounds, need.copper.max(need.hole)) {
            return None;
        }
        let body = world.thing(thing).body(world.board());
        let near = leg.outline.nearest(&body.copper, need.copper - ROUNDING);
        let near = near.filter(|near| !self.enters_tie(&leg.outline, thing, near));
        let near = near.or_else(|| leg.outline.nearest(body.hole.as_ref()?, need.hole - ROUNDING));
        Some(near?.from)
    }

    /// Everything that the leg is too close to.
    pub fn too_close(&mut self, a: Point, b: Point) -> Vec<u32> {
        let mut hits = Vec::new();
        self.each_hit(a, b, |thing, _| hits.push(thing));
        hits
    }

    /// Everything that the leg is too close to, with the figures, the worst first.
    pub fn clashes(&mut self, a: Point, b: Point) -> Vec<Clash> {
        let mut hits = Vec::new();
        self.each_hit(a, b, |thing, _| hits.push(thing));
        let mut clashes: Vec<Clash> = hits.into_iter().filter_map(|thing| self.explain(thing, a, b)).collect();
        let is_told = clashes.iter().any(|c| c.kind == ClashKind::Forbidden);
        if self.has_bans
            && !is_told
            && let Some(reason) = self.ban(a, b)
        {
            clashes.push(Clash {
                kind: ClashKind::Forbidden,
                item: None,
                at: a,
                found: 0,
                wanted: 0,
                reason,
            });
        }
        clashes.extend(self.wrong_width(a, b));
        clashes.extend(self.outside(a));
        clashes.sort_by_key(|clash| std::cmp::Reverse(clash.wanted - clash.found));
        clashes
    }

    /// A place that is not on the board, and how far it is from there.
    fn outside(&self, at: Point) -> Option<Clash> {
        let edge = self.world.nearest_edge(at).filter(|_| self.world.is_outside(at))?;
        Some(Clash {
            kind: ClashKind::Outside,
            item: None,
            at,
            found: 0,
            wanted: at.distance(edge).ceil() as Nm,
            reason: Reason::Nothing,
        })
    }

    /// Which demand of a thing is broken most.
    fn explain(&self, thing: u32, a: Point, b: Point) -> Option<Clash> {
        let world = &*self.world;
        let body = world.thing(thing).body(world.board());
        let leg = outline(a, b);
        let broken = self.demands(thing, a, b).into_iter().flatten().filter_map(|demand| {
            let other = if demand.of_hole {
                body.hole.as_ref()?
            } else {
                &body.copper
            };
            let asked = demand.own + demand.wanted.max(1);
            let near = leg.nearest(other, asked as f64 - ROUNDING)?;
            if !demand.of_hole && self.enters_tie(&leg, thing, &near) {
                return None;
            }
            // Whatever crosses the edge leaves the board.
            let leaves = demand.kind == ClashKind::Edge && near.distance <= 0.0;
            Some(Clash {
                kind: if leaves { ClashKind::Outside } else { demand.kind },
                item: Some(world.thing(thing).id),
                at: near.from,
                found: (near.distance - demand.own as f64).max(0.0).round() as Nm,
                wanted: demand.wanted,
                reason: demand.reason,
            })
        });
        broken.max_by_key(|clash| clash.wanted - clash.found)
    }

    /// The width that a rule does not allow on this leg.
    fn wrong_width(&self, a: Point, b: Point) -> Option<Clash> {
        let Tool::Track(pen) = self.tool else { return None };
        let world = &*self.world;
        // Elsewhere the width was settled when it was chosen.
        let is_special =
            world.rules().has_custom(Constraint::TrackWidth) && world.watched().has(a, b, self.tool.half());
        if !is_special {
            return None;
        }
        let asked = width_asked(world, &pen.leg(a, b));
        let is_neck = world
            .board()
            .neck_of(pen.net)
            .is_some_and(|neck| pen.width >= neck.width);
        let (kind, wanted) = match (asked.min, asked.max) {
            (Some(min), _) if pen.width < min && !is_neck => (ClashKind::TooNarrow, min),
            (_, Some(max)) if pen.width > max => (ClashKind::TooWide, max),
            _ => return None,
        };
        Some(Clash {
            kind,
            item: None,
            at: a,
            found: pen.width,
            wanted,
            reason: asked.reason,
        })
    }

    /// How far a leg can be followed from `a` before something is in the way.
    pub fn free_part(&mut self, a: Point, b: Point) -> Point {
        let steps = (b.x - a.x).abs().max((b.y - a.y).abs());
        let place = |step: Nm| part_way(a, b, step as f64 / steps.max(1) as f64);
        let (mut end, mut last, mut back) = (steps, None, 1);
        // Before the first thing in the way there may be another that asks for more room.
        while end > 0 {
            let to = if end == steps { b } else { place(end) };
            let Some(obstacle) = self.first(a, to) else {
                return to;
            };
            // Where a leg just passes something, rounding may still have it in the way.
            back = if last == Some(obstacle) { back * 2 } else { 1 };
            end = (self.free_steps(obstacle, a, end, place) + 1 - back).max(0);
            last = Some(obstacle);
        }
        a
    }

    /// How many steps from `a`, of fewer than `blocked`, one obstacle is not in the way.
    fn free_steps(&mut self, obstacle: Obstacle, a: Point, mut blocked: Nm, place: impl Fn(Nm) -> Point) -> Nm {
        let mut free = 0;
        while blocked - free > 1 {
            let middle = (free + blocked) / 2;
            let is_hit = match obstacle {
                Obstacle::Thing(thing) => {
                    let leg = Brush::new(a, place(middle), self);
                    self.hit(&leg, thing).is_some()
                }
                Obstacle::Place(..) => self.first_place(a, place(middle)).is_some(),
                Obstacle::Outside(_) => true,
            };
            if is_hit {
                blocked = middle;
            } else {
                free = middle;
            }
        }
        free
    }
}

/// A leg as it is compared with the things near it.
struct Brush {
    from: Point,
    to: Point,
    outline: Outline,
    line: Leg,
    /// Whether one of the project's own rules looks at a place it passes.
    is_watched: bool,
}

impl Brush {
    fn new(from: Point, to: Point, room: &Room) -> Self {
        Self {
            from,
            to,
            outline: outline(from, to),
            line: Leg::new(from, to, room.reach),
            is_watched: room.world.watched().has(from, to, room.tool.half()),
        }
    }
}

fn outline(a: Point, b: Point) -> Outline {
    let core = if a == b { Core::Point(a) } else { Core::Line(a, b) };
    Outline::new(vec![Part::new(core, 0.0)])
}

/// The place that is a share of the way from `a` to `b`.
fn part_way(a: Point, b: Point, share: f64) -> Point {
    let go = |a: Nm, b: Nm| a + ((b - a) as f64 * share).round() as Nm;
    Point::new(go(a.x, b.x), go(a.y, b.y))
}

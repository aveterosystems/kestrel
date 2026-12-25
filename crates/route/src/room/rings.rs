//! Where a leg can pass things.

use std::sync::Arc;

use ecad_model::{Nm, Point};
use ecad_rules::shape::{Core, Outline};

use super::demand::Need;
use super::{Obstacle, Room};
use crate::shape::{Round, around};

/// How far the corners round an arc may be from the arc itself.
const ARC: i64 = 2_000;

/// More than the short straight pieces of a curved edge are from the curve.
const JUST_ON: f64 = 10_000.0;

/// Hollow things with more corners than this are only gone round as a whole.
const MOST_CORNERS: usize = 12;

impl Room {
    /// The ring round an obstacle that a leg can follow, in order.
    pub fn ring(&mut self, obstacle: Obstacle, at: Point) -> Arc<[Point]> {
        if let Obstacle::Outside(from) = obstacle {
            return self.back_on_board(from).into_iter().collect();
        }
        if let Some(known) = self.rings.get(&obstacle) {
            return known.clone();
        }
        let ring: Arc<[Point]> = around(&self.rounds(obstacle, at), self.corners).into();
        self.rings.insert(obstacle, ring.clone());
        ring
    }

    /// The nearest place that is just on the board. From there on, its edge is in the way.
    fn back_on_board(&self, from: Point) -> Option<Point> {
        let edge = self.world.nearest_edge(from)?;
        let away = from.distance(edge).max(1.0);
        let go = |from: Nm, to: Nm| to + ((to - from) as f64 * JUST_ON / away).round() as Nm;
        Some(Point::new(go(from.x, edge.x), go(from.y, edge.y)))
    }

    /// The places where a leg may turn to get past an obstacle: the corners of the ring, and for something
    /// hollow also those round its own corners.
    pub fn turns(&mut self, obstacle: Obstacle, at: Point) -> Vec<Point> {
        let ring = self.ring(obstacle, at);
        let mut turns = ring.to_vec();
        let rounds = self.rounds(obstacle, at);
        if self.is_hollow(obstacle) && rounds.len() <= MOST_CORNERS {
            turns.extend(rounds.iter().flat_map(|&round| around(&[round], self.corners)));
        }
        turns
    }

    fn is_hollow(&self, obstacle: Obstacle) -> bool {
        let Obstacle::Thing(n) = obstacle else { return false };
        let body = self.world.thing(n).body(self.world.board());
        match &body.copper.parts[..] {
            [] => false,
            [one] => matches!(&one.core, Core::Area(area) if area.sides().len() > 4),
            _ => true,
        }
    }

    fn rounds(&mut self, obstacle: Obstacle, at: Point) -> Vec<Round> {
        let half = self.tool.half() as f64;
        let thing = match obstacle {
            Obstacle::Thing(n) => n,
            Obstacle::Outside(_) => return Vec::new(),
            Obstacle::Place(min, max) => {
                let others = [Point::new(min.x, max.y), Point::new(max.x, min.y)];
                return [min, max].into_iter().chain(others).map(|p| (p, half + 1.0)).collect();
            }
        };
        let is_watched = self.world.watched().has(at, at, self.tool.half());
        let Need { copper, hole } = self.need(thing, at, at, is_watched);
        let body = self.world.thing(thing).body(self.world.board());
        let mut rounds = Vec::new();
        if copper > 0.0 {
            add(&body.copper, copper, &mut rounds);
        }
        if let Some(outline) = body.hole.as_ref().filter(|_| hole > 0.0) {
            add(outline, hole, &mut rounds);
        }
        rounds
    }
}

/// The places that make up an outline, each with what to keep from it.
fn add(outline: &Outline, need: f64, rounds: &mut Vec<Round>) {
    for part in &outline.parts {
        let radius = part.radius + need;
        match &part.core {
            Core::Point(p) => rounds.push((*p, radius)),
            Core::Line(a, b) => rounds.extend([(*a, radius), (*b, radius)]),
            Core::Arc(arc, _) => {
                let along = arc.flatten(ARC);
                rounds.extend(along.into_iter().map(|p| (p, radius + ARC as f64)));
            }
            Core::Area(area) => rounds.extend(area.rings().first().into_iter().flatten().map(|&p| (p, radius))),
        }
    }
}

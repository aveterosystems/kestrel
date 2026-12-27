//! Moves that make order: next to another body and in line with it, or to the edge of the board.

use ecad_model::{Nm, Point};

use super::Anneal;
use crate::scene::{Kind, Spot, middle, reach, way};

impl Anneal<'_> {
    /// Against another body with their middles or edges in line, or against the edge it is to be at.
    pub(super) fn lined_up(&mut self, body: usize) -> Option<Spot> {
        if let Some((faces, overhang)) = self.edge_of(body).filter(|_| self.dice.below(3) > 0) {
            return self.at_the_edge(body, faces, overhang);
        }
        let other = if self.dice.below(2) == 0 {
            self.pin_pair(body)?.1.0 as usize
        } else {
            let there = self.dice.pick(&self.scene.movable).copied()?;
            self.closest_to(body, there)?
        };
        let like = if self.dice.below(2) == 0 { body } else { other };
        let turn = self.spots[like].turn.min(self.scene.bodies[body].poses.len() as u8 - 1);
        self.beside(body, turn, other)
    }

    /// The way it faces and how far it hangs over, for one that is wished to be at the edge.
    fn edge_of(&self, body: usize) -> Option<(f64, Nm)> {
        let kinds = self.scene.wants_of[body]
            .iter()
            .map(|&want| &self.scene.wants[want as usize].kind);
        let mut edges = kinds.filter_map(|kind| match *kind {
            Kind::Edge {
                body: b,
                faces,
                overhang,
            } if b as usize == body => Some((faces, overhang)),
            _ => None,
        });
        edges.next()
    }

    /// On one of the four sides of another body, touching it or with room for tracks.
    fn beside(&mut self, body: usize, turn: u8, other: usize) -> Option<Spot> {
        let scene = self.scene;
        let own = scene.around(body, Spot { at: Point::ZERO, turn });
        let next = scene.around(other, self.spots[other]);
        let tracks = if self.dice.below(2) == 0 {
            0
        } else {
            self.halo[body] + self.halo[other]
        };
        let gap = scene.gap(body, other) + tracks;
        let (is_across, is_after, line) = (self.dice.below(2) == 0, self.dice.below(2) == 0, self.dice.below(4));
        // Rounding is away from the other, so that the two do not overlap.
        let up = |v: Nm| -(-v).div_euclid(scene.grid) * scene.grid;
        let after = |(low, high): (Nm, Nm), (own_low, own_high): (Nm, Nm)| match is_after {
            true => up(high + gap - own_low),
            false => -up(-(low - gap - own_high)),
        };
        let level = |(low, high): (Nm, Nm), (own_low, own_high): (Nm, Nm)| match line {
            0 => low - own_low,
            1 => high - own_high,
            _ => (low + high - own_low - own_high) / 2,
        };
        let across = ((next.min.x, next.max.x), (own.min.x, own.max.x));
        let down = ((next.min.y, next.max.y), (own.min.y, own.max.y));
        let at = match is_across {
            true => Point::new(
                after(across.0, across.1),
                scene.on_grid(Point::new(0, level(down.0, down.1))).y,
            ),
            false => Point::new(
                scene.on_grid(Point::new(level(across.0, across.1), 0)).x,
                after(down.0, down.1),
            ),
        };
        Some(Spot { at, turn })
    }

    /// The closest of a few others, `there` among them.
    fn closest_to(&mut self, body: usize, there: usize) -> Option<usize> {
        let here = self.middle_of(body);
        let mut best = there;
        for _ in 0..8 {
            let other = *self.dice.pick(&self.scene.movable)?;
            let is_closer = here.distance(self.middle_of(other)) < here.distance(self.middle_of(best));
            if other != body && (best == body || is_closer) {
                best = other;
            }
        }
        (best != body).then_some(best)
    }

    /// Turned any way, and as far to the front as it goes.
    fn at_the_edge(&mut self, body: usize, faces: f64, overhang: Nm) -> Option<Spot> {
        let scene = self.scene;
        let turn = self.dice.below(scene.bodies[body].poses.len()) as u8;
        let way = way(faces + 90.0 * f64::from(turn));
        let own = scene.around(body, Spot { at: Point::ZERO, turn });
        // From where it is, or from anywhere, as the other edges are far.
        let bounds = scene.ground.bounds;
        let mut from = self.middle_of(body);
        if self.dice.below(2) == 0 {
            from.x = self.dice.between(bounds.min.x as f64, bounds.max.x as f64) as Nm;
            from.y = self.dice.between(bounds.min.y as f64, bounds.max.y as f64) as Nm;
        }
        // A little less far, so that rounding does not put it over the edge.
        let along = scene.ground.edge_along(from, way)? - reach(&own, way) + overhang as f64 - scene.grid as f64 / 2.0;
        let to = from + Point::new((way.0 * along) as Nm, (way.1 * along) as Nm);
        Some(Spot {
            at: scene.on_grid(to - middle(&own)),
            turn,
        })
    }
}

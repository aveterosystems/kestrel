//! What annealing tries: shifts, turns, swaps, and going to where a designer would look first.

use ecad_model::{Nm, Point};

use super::Anneal;
use crate::scene::{Kind, PinAt, Spot, middle, reach, way};

/// One or two bodies and where they go.
pub(super) type Moves = ([(usize, Spot); 2], usize);

impl Anneal<'_> {
    pub(super) fn pick_move(&mut self) -> Option<Moves> {
        let scene = self.scene;
        let body = *self.dice.pick(&scene.movable)?;
        let one = |spot: Spot| Some(([(body, spot); 2], 1));
        match self.dice.unit() {
            u if u < 0.4 => one(self.shifted(body)),
            u if u < 0.55 => one(self.turned(body)?),
            u if u < 0.7 => self.swapped(body),
            u if u < 0.85 => one(self.beside_a_pin(body)?),
            _ => one(self.lined_up(body)?),
        }
    }

    /// Off by up to the window, half the time along one axis only.
    fn shifted(&mut self, body: usize) -> Spot {
        let Spot { at, turn } = self.spots[body];
        let mut step = || (self.dice.between(-1.0, 1.0) * self.window) as Nm;
        let mut by = Point::new(step(), step());
        match self.dice.below(4) {
            0 => by.x = 0,
            1 => by.y = 0,
            _ => {}
        }
        Spot {
            at: self.scene.on_grid(at + by),
            turn,
        }
    }

    /// Another way round about its middle.
    fn turned(&mut self, body: usize) -> Option<Spot> {
        let turns = self.scene.bodies[body].poses.len();
        let turn = (self.spots[body].turn as usize + 1 + self.dice.below(turns.checked_sub(1)?.max(1))) % turns;
        (turns > 1).then(|| self.with_middle(body, turn as u8, self.middle_of(body)))
    }

    fn with_middle(&self, body: usize, turn: u8, at: Point) -> Spot {
        let own = middle(&self.scene.around(body, Spot { at: Point::ZERO, turn }));
        Spot {
            at: self.scene.on_grid(at - own),
            turn,
        }
    }

    /// The place of another, which comes here.
    fn swapped(&mut self, body: usize) -> Option<Moves> {
        let scene = self.scene;
        let other = *self.dice.pick(&scene.movable)?;
        if other == body {
            return None;
        }
        let place = |own: usize, to: usize| {
            let turn = self.spots[own].turn;
            // Alike parts swap exactly, so rows stay rows.
            (own, self.with_middle(own, turn, self.middle_of(to)))
        };
        Some(([place(body, other), place(other, body)], 2))
    }

    /// One of its pins next to a pin it is to be joined with.
    fn beside_a_pin(&mut self, body: usize) -> Option<Spot> {
        let (own, other) = self.pin_pair(body)?;
        let turn = self.dice.below(self.scene.bodies[body].poses.len()) as u8;
        let there = self.scene.pin(other, &self.spots);
        let here = self.scene.bodies[body].poses[turn as usize].pins[own.1 as usize];
        let reach = self.window.min(5e6);
        let mut near = || (self.dice.between(-1.0, 1.0) * reach) as Nm;
        let by = Point::new(near(), near());
        Some(Spot {
            at: self.scene.on_grid(there - here + by),
            turn,
        })
    }

    /// A pin of a body and one elsewhere on the same net.
    fn pin_pair(&mut self, body: usize) -> Option<(PinAt, PinAt)> {
        let scene = self.scene;
        // A wish says more than a net does.
        if self.dice.below(2) == 0
            && let Some(&want) = self.dice.pick(&scene.wants_of[body])
            && let Kind::Near {
                from: (b, Some(pin)),
                to,
                ..
            } = scene.wants[want as usize].kind
            && b != to.0
        {
            let from = (b, pin);
            return Some(if b as usize == body { (from, to) } else { (to, from) });
        }
        let wire = &scene.wires[*self.dice.pick(&scene.wires_of[body])? as usize];
        let (own, other) = (*self.dice.pick(&wire.pins)?, *self.dice.pick(&wire.pins)?);
        let own = if own.0 as usize == body {
            own
        } else {
            *wire.pins.iter().find(|pin| pin.0 as usize == body)?
        };
        (other.0 as usize != body && !wire.is_poured).then_some((own, other))
    }

    /// Against another body with their middles or edges in line, or against the edge it is to be at.
    fn lined_up(&mut self, body: usize) -> Option<Spot> {
        let scene = self.scene;
        let edge = scene.wants_of[body]
            .iter()
            .find_map(|&want| match scene.wants[want as usize].kind {
                Kind::Edge {
                    body: b,
                    faces,
                    overhang,
                } if b as usize == body => Some((faces, overhang)),
                _ => None,
            });
        if let Some((faces, overhang)) = edge.filter(|_| self.dice.below(3) > 0) {
            return self.at_the_edge(body, faces, overhang);
        }
        let other = if self.dice.below(2) == 0 {
            self.pin_pair(body)?.1.0 as usize
        } else {
            let there = self.dice.pick(&scene.movable).copied()?;
            self.closest_to(body, there)?
        };
        let turn = if self.dice.below(2) == 0 {
            self.spots[body].turn
        } else {
            self.spots[other].turn
        };
        let turn = turn.min(scene.bodies[body].poses.len() as u8 - 1);
        let own = scene.around(body, Spot { at: Point::ZERO, turn });
        let next = scene.around(other, self.spots[other]);
        let gap = scene.gap(body, other)
            + if self.dice.below(2) == 0 {
                0
            } else {
                self.halo[body] + self.halo[other]
            };
        let (is_across, is_after) = (self.dice.below(2) == 0, self.dice.below(2) == 0);
        // Rounding is away from the other, so that the two do not overlap.
        let grid = scene.grid;
        let up = |v: Nm| v.div_euclid(grid) * grid + if v.rem_euclid(grid) == 0 { 0 } else { grid };
        let beside = |low: Nm, high: Nm, own_low: Nm, own_high: Nm| {
            if is_after {
                up(high + gap - own_low)
            } else {
                -up(-(low - gap - own_high))
            }
        };
        let in_line = |low: Nm, high: Nm, own_low: Nm, own_high: Nm, which: usize| match which {
            0 => low - own_low,
            1 => high - own_high,
            _ => (low + high - own_low - own_high) / 2,
        };
        let which = self.dice.below(4);
        let at = if is_across {
            Point::new(
                beside(next.min.x, next.max.x, own.min.x, own.max.x),
                scene
                    .on_grid(Point::new(
                        0,
                        in_line(next.min.y, next.max.y, own.min.y, own.max.y, which),
                    ))
                    .y,
            )
        } else {
            Point::new(
                scene
                    .on_grid(Point::new(
                        in_line(next.min.x, next.max.x, own.min.x, own.max.x, which),
                        0,
                    ))
                    .x,
                beside(next.min.y, next.max.y, own.min.y, own.max.y),
            )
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

//! What annealing tries: shifts, turns, swaps, and going to where a designer would look first.

use ecad_model::{Nm, Point};

use super::Anneal;
use crate::scene::{Kind, PinAt, Spot, middle};

/// Bodies and where they go: mostly one or two.
pub(super) type Moves = Vec<(usize, Spot)>;

/// How many of the moves are of a whole block.
const OF_BLOCKS: f64 = 0.04;

impl Anneal<'_> {
    pub(super) fn pick_move(&mut self) -> Option<Moves> {
        let scene = self.scene;
        if !scene.blocks.is_empty() && self.dice.unit() < OF_BLOCKS {
            return self.block_moved();
        }
        let body = *self.dice.pick(&scene.movable)?;
        let one = |spot: Spot| Some(vec![(body, spot)]);
        match self.dice.unit() {
            u if u < 0.4 => one(self.shifted(body)),
            u if u < 0.55 => one(self.turned(body)?),
            u if u < 0.7 => self.swapped(body),
            u if u < 0.85 => one(self.beside_a_pin(body)?),
            _ => self.lined_up(body),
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
            at: self.scene.on_grid(body, at + by),
            turn,
        }
    }

    /// Another way round about its middle.
    fn turned(&mut self, body: usize) -> Option<Spot> {
        let turns = self.scene.bodies[body].poses.len();
        let turn = (self.spots[body].turn as usize + 1 + self.dice.below(turns.checked_sub(1)?.max(1))) % turns;
        (turns > 1).then(|| self.with_middle(body, turn as u8, self.middle_of(body)))
    }

    pub(super) fn with_middle(&self, body: usize, turn: u8, at: Point) -> Spot {
        let own = middle(&self.scene.around(body, Spot { at: Point::ZERO, turn }));
        Spot {
            at: self.scene.on_grid(body, at - own),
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
        Some(vec![place(body, other), place(other, body)])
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
            at: self.scene.on_grid(body, there - here + by),
            turn,
        })
    }

    /// A pin of a body and one elsewhere on the same net.
    pub(super) fn pin_pair(&mut self, body: usize) -> Option<(PinAt, PinAt)> {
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
}

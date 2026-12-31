//! What pulls the bodies: their wires, the wishes that work like one, and lines that cross.

use super::pull::{self, Place};
use super::{Global, NM, round};
use crate::scene::{Kind, PinAt};
use crate::search::anneal::Line;

/// Slopes of each that moves, by the place of its body among all.
struct Slopes {
    numbers: Vec<usize>,
    all: Vec<Place>,
}

impl Slopes {
    /// Bodies that stay have none.
    fn add(&mut self, body: u32, axis: usize, by: f64) {
        if let Some(slope) = self.all.get_mut(self.numbers[body as usize]) {
            slope[axis] += by;
        }
    }
}

impl Global<'_> {
    /// How the length of the wires and the crossings grow with the place of each.
    pub(super) fn pull(&self) -> Vec<Place> {
        let mut slopes = Slopes {
            numbers: self.numbers(),
            all: vec![[0.0; 2]; self.at.len()],
        };
        for wire in self.scene.wires.iter().filter(|wire| !wire.is_poured) {
            self.shorten(&wire.pins, 1.0, &mut slopes);
        }
        for want in &self.scene.wants {
            match &want.kind {
                Kind::Near {
                    from: (b, Some(pin)),
                    to,
                    ..
                } => self.shorten(&[(*b, *pin), *to], want.weight, &mut slopes),
                Kind::Loop(pins) => self.shorten(pins, want.weight, &mut slopes),
                Kind::Block(bodies) => self.gather(bodies, want.weight, &mut slopes),
                _ => {}
            }
        }
        self.untangle(&mut slopes);
        slopes.all
    }

    fn shorten(&self, pins: &[PinAt], weight: f64, slopes: &mut Slopes) {
        let places: Vec<Place> = pins.iter().map(|&pin| self.pin(pin, &slopes.numbers)).collect();
        for axis in 0..2 {
            let along: Vec<f64> = places.iter().map(|p| p[axis]).collect();
            // As smooth as the squares of the field are coarse (ePlace, section 5).
            pull::wire(&along, self.square[axis], weight, |n, by| {
                slopes.add(pins[n].0, axis, by)
            });
        }
    }

    /// Draws the middles of some bodies together.
    fn gather(&self, bodies: &[u32], weight: f64, slopes: &mut Slopes) {
        let places: Vec<Place> = bodies.iter().map(|&b| self.middle(b, &slopes.numbers)).collect();
        for axis in 0..2 {
            let along: Vec<f64> = places.iter().map(|p| p[axis]).collect();
            pull::wire(&along, self.square[axis], weight, |n, by| {
                slopes.add(bodies[n], axis, by)
            });
        }
    }

    fn untangle(&self, slopes: &mut Slopes) {
        let lines = self.lines();
        let ends = |(_, pins): &(Line, [PinAt; 2])| pins.map(|pin| self.pin(pin, &slopes.numbers));
        let places: Vec<[Place; 2]> = lines.iter().map(ends).collect();
        for (n, (line, pins)) in lines.iter().enumerate() {
            for (m, (other, others)) in lines.iter().enumerate().skip(n + 1) {
                if !line.may_cross(other) {
                    continue;
                }
                let ends = [places[n][0], places[n][1], places[m][0], places[m][1]];
                let Some((_, by_end)) = pull::crossing(ends) else {
                    continue;
                };
                for (pin, slope) in pins.iter().chain(others).zip(by_end) {
                    // Where two lines are nearly level the slope has no end.
                    let by = slope.map(|by| self.settings.crossing * by.clamp(-1.0, 1.0));
                    (0..2).for_each(|axis| slopes.add(pin.0, axis, by[axis]));
                }
            }
        }
    }

    fn middle(&self, b: u32, numbers: &[usize]) -> Place {
        if let Some(at) = self.at.get(numbers[b as usize]) {
            return *at;
        }
        let spot = self.spots[b as usize];
        let middle = round(&self.scene.bodies[b as usize], spot.turn).1;
        let from = spot.at - self.scene.ground.bounds.min;
        [from.x as f64 * NM + middle[0], from.y as f64 * NM + middle[1]]
    }

    /// Where a pin is.
    fn pin(&self, (b, pin): PinAt, numbers: &[usize]) -> Place {
        let (body, spot) = (&self.scene.bodies[b as usize], self.spots[b as usize]);
        let own = body.poses[spot.turn as usize].pins[pin as usize];
        let base = match self.at.get(numbers[b as usize]) {
            Some(at) => {
                let middle = round(body, spot.turn).1;
                [at[0] - middle[0], at[1] - middle[1]]
            }
            None => {
                let from = spot.at - self.scene.ground.bounds.min;
                [from.x as f64 * NM, from.y as f64 * NM]
            }
        };
        [base[0] + own.x as f64 * NM, base[1] + own.y as f64 * NM]
    }

    /// The place of each body among those that move, or none.
    fn numbers(&self) -> Vec<usize> {
        let mut numbers = vec![usize::MAX; self.scene.bodies.len()];
        self.scene.movable.iter().enumerate().for_each(|(n, &b)| numbers[b] = n);
        numbers
    }

    fn lines(&self) -> Vec<(Line, [PinAt; 2])> {
        let spots = self.spots();
        let links = self.scene.links(&spots);
        links
            .iter()
            .map(|link| (Line::of(self.scene, link, &spots), [link.from, link.to]))
            .collect()
    }
}

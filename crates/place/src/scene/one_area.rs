//! The pads of a supply so that one piece of copper can join them: close to each other, with no pads of other nets in
//! between.

use ecad_model::{Nm, Point, to_mm};

use super::wires::{PinAt, tree};
use super::{Body, Scene, Spot};

/// From here on two pads are joined by a run or another layer, which pads in the way don't matter to. Longer is worse
/// still, or a converter ends up across the board from where its supply comes in.
const APART: f64 = 10.0;
/// What a pad of another net in the way counts for. The copper has to go round it and back.
const IN_THE_WAY: f64 = 3.0;

pub(crate) struct OneArea {
    /// Those of the supply.
    pins: Vec<PinAt>,
    /// All others of the same bodies, and how far each reaches from its middle at least.
    others: Vec<(PinAt, Nm)>,
}

impl OneArea {
    /// `None` when there is nothing to join.
    pub fn of(pins: Vec<PinAt>, bodies: &[Body]) -> Option<Self> {
        let net = |(b, p): PinAt| bodies[b as usize].pins[p as usize].net;
        let own = net(*pins.first()?);
        let mut on: Vec<u32> = pins.iter().map(|pin| pin.0).collect();
        on.sort_unstable();
        on.dedup();
        if on.len() < 2 {
            return None;
        }
        let all = on.iter().flat_map(|&b| {
            let pins = (0..).zip(&bodies[b as usize].pins);
            pins.map(move |(p, pin)| ((b, p), pin))
        });
        let others = all.filter(|(_, pin)| pin.net != own).map(|(at, pin)| (at, pin.inside));
        Some(Self {
            others: others.collect(),
            pins,
        })
    }

    pub fn bodies(&self) -> impl Iterator<Item = u32> {
        self.pins.iter().map(|pin| pin.0)
    }

    /// In millimetres.
    pub fn off(&self, scene: &Scene, spots: &[Spot]) -> f64 {
        let side = |(b, p): PinAt| scene.bodies[b as usize].pins[p as usize].side;
        let places: Vec<Point> = self.pins.iter().map(|&pin| scene.pin(pin, spots)).collect();
        let others = || {
            self.others
                .iter()
                .map(|&(pin, inside)| (side(pin), scene.pin(pin, spots), inside))
        };
        let others: Vec<(Option<u8>, Point, Nm)> = others().collect();
        let joined = tree(&places).into_iter().map(|(a, b)| {
            let length = places[a].distance(places[b]) * 1e-6;
            if length >= APART {
                return length;
            }
            let on = side(self.pins[a]).or(side(self.pins[b]));
            let is_in_the_way = |&&(side, at, inside): &&(Option<u8>, Point, Nm)| {
                (side.is_none() || on.is_none() || side == on) && beside(at, places[a], places[b]) < inside as f64
            };
            length + IN_THE_WAY * others.iter().filter(is_in_the_way).count() as f64
        });
        joined.sum()
    }
}

/// How far a point is from the line between two others, in nanometres.
fn beside(p: Point, a: Point, b: Point) -> f64 {
    let (along, to) = (b - a, p - a);
    let along = (to_mm(along.x), to_mm(along.y));
    let to = (to_mm(to.x), to_mm(to.y));
    let length = along.0 * along.0 + along.1 * along.1;
    let share = match length > 0.0 {
        true => ((to.0 * along.0 + to.1 * along.1) / length).clamp(0.0, 1.0),
        false => 0.0,
    };
    (to.0 - share * along.0).hypot(to.1 - share * along.1) * 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_beside_the_nearest_of_a_line() {
        let at = |x: Nm, y: Nm| Point::new(x * 1_000_000, y * 1_000_000);
        let beside = |p| beside(p, at(0, 0), at(4, 0)).round() as Nm;
        assert_eq!(beside(at(2, 1)), 1_000_000);
        assert_eq!(beside(at(7, 4)), 5_000_000);
        assert_eq!(super::beside(at(3, 4), at(0, 0), at(0, 0)).round() as Nm, 5_000_000);
    }
}

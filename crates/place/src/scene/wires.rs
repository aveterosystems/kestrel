//! Which pins have to be joined.

use std::collections::HashSet;

use ecad_model::*;
use ecad_rules::{BoardEdge, shape::twice_area};

use super::{Body, Scene, Spot};

/// A pin, by the place of its body and its own in the body's list.
pub(crate) type PinAt = (u32, u32);

/// The pins of one net.
pub(crate) struct Wire {
    pub pins: Vec<PinAt>,
    /// A copper area joins it wherever its pins are, so its length and what it crosses say little.
    pub is_poured: bool,
}

/// A straight line from one pin of a net to another.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub wire: u32,
    pub from: PinAt,
    pub to: PinAt,
}

/// The nets with pins on more than one body, in the order of the board. Those inside a body count where it has several
/// shapes, as they are longer in some.
pub(super) fn wires(bodies: &[Body], names: usize, is_poured: impl Fn(NetId) -> bool) -> Vec<Wire> {
    let mut by_net: Vec<Vec<PinAt>> = vec![Vec::new(); names];
    for (b, body) in (0..).zip(bodies) {
        for (p, pin) in (0..).zip(&body.pins) {
            if let Some(pins) = by_net.get_mut(pin.net.0 as usize).filter(|_| pin.net != NetId::NONE) {
                pins.push((b, p));
            }
        }
    }
    let nets = (0..).map(NetId).zip(by_net);
    let is_wire = |(_, pins): &(NetId, Vec<PinAt>)| {
        let is_inside = |pin: &PinAt| pin.0 == pins[0].0;
        pins.len() > 1 && (!pins.iter().all(is_inside) || bodies[pins[0].0 as usize].has_shapes())
    };
    nets.filter(is_wire)
        .map(|(net, pins)| Wire {
            pins,
            is_poured: is_poured(net),
        })
        .collect()
}

/// The nets with a copper area over at least a third of the board. A smaller one is laid once the parts are in place,
/// as tracks are.
pub(super) fn poured(board: &Board) -> HashSet<NetId> {
    let edge = Rect::around(BoardEdge::new(board).sides().map(|side| side.0));
    let least = if edge.is_empty() { 0.0 } else { super::area(&edge) / 3.0 };
    let areas = board.zones.iter().filter(|zone| zone.keepout.is_none());
    let is_large = |zone: &Zone| {
        zone.outline
            .first()
            .is_some_and(|ring| twice_area(ring).abs() / 2.0 >= least)
    };
    areas.filter(|zone| is_large(zone)).map(|zone| zone.net).collect()
}

/// The shortest tree of straight lines that joins some places, by R. C. Prim, "Shortest connection networks and some
/// generalizations", Bell System Technical Journal 36(6), 1957. It starts at the first.
pub(crate) fn tree(places: &[Point]) -> Vec<(usize, usize)> {
    let mut near: Vec<(f64, usize)> = places.iter().map(|p| (p.distance(places[0]), 0)).collect();
    let mut left: Vec<usize> = (1..places.len()).collect();
    let mut lines = Vec::with_capacity(left.len());
    while let Some(at) = (0..left.len()).min_by(|&a, &b| near[left[a]].0.total_cmp(&near[left[b]].0)) {
        let next = left.swap_remove(at);
        lines.push((near[next].1, next));
        for &other in &left {
            let distance = places[other].distance(places[next]);
            if distance < near[other].0 {
                near[other] = (distance, next);
            }
        }
    }
    lines
}

/// Half the way round the box about some places, in nanometres.
pub(crate) fn half_round(places: impl Iterator<Item = Point>) -> f64 {
    let around = ecad_model::Rect::around(places);
    if around.is_empty() {
        return 0.0;
    }
    (around.max.x - around.min.x + around.max.y - around.min.y) as f64
}

impl Scene {
    /// The lines that join every net that is not poured, with the bodies at some spots.
    pub fn links(&self, spots: &[Spot]) -> Vec<Link> {
        let mut links = Vec::new();
        for (n, wire) in (0..).zip(&self.wires).filter(|(_, wire)| !wire.is_poured) {
            let places: Vec<Point> = wire.pins.iter().map(|&pin| self.pin(pin, spots)).collect();
            links.extend(tree(&places).into_iter().map(|(from, to)| Link {
                wire: n,
                from: wire.pins[from],
                to: wire.pins[to],
            }));
        }
        links
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_takes_the_shortest_lines() {
        let places = [(0, 0), (10, 0), (1, 0), (10, 2)].map(|(x, y)| Point::new(x, y));
        assert_eq!(tree(&places), [(0, 2), (2, 1), (1, 3)]);
        assert!(tree(&[]).is_empty() && tree(&places[..1]).is_empty());
        assert_eq!(half_round(places.into_iter()), 12.0);
    }
}

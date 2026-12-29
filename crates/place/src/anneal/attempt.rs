//! Trying a move: what it changes is worked out anew, and it is taken by the rule of N. Metropolis et al., "Equation of
//! state calculations by fast computing machines", Journal of Chemical Physics 21, 1953.

use super::{Anneal, Line};
use crate::scene::Spot;

impl Anneal<'_> {
    /// Whether it was taken.
    pub(super) fn attempt(&mut self, heat: f64) -> bool {
        let Some(moves) = self.pick_move() else {
            return false;
        };
        let moves = &moves[..];
        let limit = -heat * self.dice.unit().max(1e-12).ln();
        let wires = merged(moves.iter().map(|&(body, _)| &self.scene.wires_of[body]));
        let wants = merged(moves.iter().map(|&(body, _)| &self.scene.wants_of[body]));
        let links = merged(moves.iter().map(|&(body, _)| &self.links_of[body]));
        let sum = |cost: &[f64], which: &[u32]| which.iter().map(|&n| cost[n as usize]).sum::<f64>();
        let before = self.near_all(moves) + sum(&self.wire_cost, &wires) + sum(&self.want_cost, &wants);
        let crossed = self.lines.crossings_of(&links);
        let old: Vec<Spot> = moves.iter().map(|&(body, _)| self.spots[body]).collect();
        moves.iter().for_each(|&(body, spot)| self.put(body, spot));
        let wire_cost: Vec<f64> = wires.iter().map(|&n| self.wire(n as usize)).collect();
        let want_cost: Vec<f64> = wants.iter().map(|&n| self.want(n as usize)).collect();
        let after = wire_cost.iter().sum::<f64>() + want_cost.iter().sum::<f64>() + self.near_all(moves);
        // So many crossings may be left. They are the slowest to count, so they come last.
        let most = ((limit + before - after) / self.weights.crossing).floor() + crossed as f64;
        if most < 0.0 || !self.redraw(&links, most as i64) {
            moves
                .iter()
                .zip(old)
                .for_each(|(&(body, _), spot)| self.put(body, spot));
            return false;
        }
        wires
            .iter()
            .zip(wire_cost)
            .for_each(|(&n, cost)| self.wire_cost[n as usize] = cost);
        wants
            .iter()
            .zip(want_cost)
            .for_each(|(&n, cost)| self.want_cost[n as usize] = cost);
        true
    }

    /// What the bodies that move cost with those next to them, with each pair of them counted once.
    fn near_all(&self, moves: &[(usize, Spot)]) -> f64 {
        let is_before = |n: usize, other: usize| moves[..n].iter().any(|(body, _)| *body == other);
        let near = |n: usize| self.near(moves[n].0, |other| is_before(n, other));
        (0..moves.len()).map(near).sum()
    }

    /// Draws some lines where their pins are now, unless they are then in more than `most` crossings.
    fn redraw(&mut self, links: &[u32], most: i64) -> bool {
        let line = |&n: &u32| Line::of(self.scene, &self.links[n as usize], &self.spots);
        let new: Vec<Line> = links.iter().map(line).collect();
        self.lines.change(links, &new, most)
    }
}

/// Lists in order as one in order, each number once.
fn merged<'l>(lists: impl Iterator<Item = &'l Vec<u32>>) -> Vec<u32> {
    let mut all: Vec<u32> = Vec::new();
    lists.for_each(|list| all.extend(list));
    all.sort_unstable();
    all.dedup();
    all
}

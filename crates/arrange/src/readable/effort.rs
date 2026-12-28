//! How much is tried for a drawing: a lot for a small one, and less for one that takes longer. The amounts are what a
//! hundred parts in two seconds allow.

use super::scene::Scene;

/// How often every block is placed again at most.
pub(super) const ROUNDS: usize = 4;

pub(super) struct Effort {
    /// How many orders to place the blocks in are tried.
    pub beginnings: usize,
    /// How many of those drawings go on after the first round.
    pub promising: usize,
    /// How many of those are improved by pairs.
    pub improved: usize,
    /// How many places are tried for a block with all its wires.
    pub tries: usize,
    /// The same for each block of a pair.
    pub pair_tries: usize,
}

impl Effort {
    pub fn on(scene: &Scene) -> Self {
        let (beginnings, promising, improved, tries, pair_tries) = match scene.joints() {
            0..=60 => (8, 8, 4, 24, 8),
            61..=150 => (8, 3, 2, 12, 3),
            151..=250 => (4, 3, 2, 8, 3),
            _ => (4, 2, 1, 8, 2),
        };
        Self {
            beginnings,
            promising,
            improved,
            tries,
            pair_tries,
        }
    }

    /// How often a block is placed, for following the work.
    pub fn steps(&self, scene: &Scene) -> usize {
        let each = 2 * self.beginnings + (ROUNDS - 1) * self.promising + (ROUNDS + 1) * self.improved;
        each * scene.blocks.len()
    }
}

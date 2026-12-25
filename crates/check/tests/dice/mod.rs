//! Numbers that look like chance and are the same on every run.

use ecad_model::Point;

pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit.max(1)
    }

    /// Up to so many nanometres each way.
    pub fn step(&mut self, most: i64) -> Point {
        let mut one = || self.below(2 * most as usize + 1) as i64 - most;
        Point::new(one(), one())
    }
}

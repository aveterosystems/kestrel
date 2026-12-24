//! A box in space, for what has to be in the picture.

/// A box in space, in nanometres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Volume {
    pub const EMPTY: Self = Self {
        min: [f64::MAX; 3],
        max: [f64::MIN; 3],
    };

    pub fn is_empty(&self) -> bool {
        (0..3).any(|i| self.min[i] > self.max[i])
    }

    pub fn add(&mut self, p: [f64; 3]) {
        self.min = [0, 1, 2].map(|i| self.min[i].min(p[i]));
        self.max = [0, 1, 2].map(|i| self.max[i].max(p[i]));
    }

    pub fn union(mut self, o: Self) -> Self {
        if !o.is_empty() {
            self.add(o.min);
            self.add(o.max);
        }
        self
    }

    pub fn corners(&self) -> [[f64; 3]; 8] {
        [0, 1, 2, 3, 4, 5, 6, 7].map(|k| [0, 1, 2].map(|i| if k >> i & 1 == 0 { self.min[i] } else { self.max[i] }))
    }
}

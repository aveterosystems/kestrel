//! A square in nanometres, and values that run evenly between its corners.

use super::{Key, Xy};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Square {
    pub min: Xy,
    pub side: f64,
}

impl Square {
    /// The square of a key inside the square that holds the whole mesh.
    pub(super) fn of(root: Self, key: Key) -> Self {
        let side = root.side / (1u64 << key.level) as f64;
        Self {
            min: [root.min[0] + key.x as f64 * side, root.min[1] + key.y as f64 * side],
            side,
        }
    }

    pub(crate) fn local(&self, p: Xy) -> Xy {
        [(p[0] - self.min[0]) / self.side, (p[1] - self.min[1]) / self.side]
    }

    /// Corners in the order of [`corner_weights`].
    pub(crate) fn corner(&self, i: usize) -> Xy {
        [
            self.min[0] + (i & 1) as f64 * self.side,
            self.min[1] + (i >> 1) as f64 * self.side,
        ]
    }

    pub(crate) fn mid(&self) -> Xy {
        self.min.map(|v| v + self.side / 2.0)
    }
}

/// The four corner weights at a place inside a square: top left, top right, bottom left, bottom right.
pub(crate) fn corner_weights([x, y]: Xy) -> [f64; 4] {
    [(1.0 - x) * (1.0 - y), x * (1.0 - y), (1.0 - x) * y, x * y]
}

/// The slope of a value given at the four corners, per side length.
pub(crate) fn slope(v: [f64; 4], [x, y]: Xy) -> Xy {
    [
        (v[1] - v[0]) * (1.0 - y) + (v[3] - v[2]) * y,
        (v[2] - v[0]) * (1.0 - x) + (v[3] - v[1]) * x,
    ]
}

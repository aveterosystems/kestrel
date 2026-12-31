//! The magnetic moment of the current the solver found, for one ampere: how strongly a loop radiates, and which way.
//!
//! A loop much smaller than a wavelength radiates as a magnetic dipole, whose strength is its moment
//! m = ½ ∮ r × I dl (C. R. Paul, *Introduction to Electromagnetic Compatibility*, 2nd ed., 2006, §7.1.2). For a flat
//! loop of one turn that is the area it encloses, across which it points. Here it is summed over every piece of copper,
//! so the currents that a plane beneath carries the other way take away from it, and the loop through a via counts with
//! its height.

use super::currents::{Currents, Upright};

impl Currents {
    /// Square metres for each ampere along x, y and down into the board. Its length is the area the loop radiates with.
    pub fn moment(&self) -> [f64; 3] {
        let mut moment = [0.0; 3];
        let mut add = |at: [f64; 3], along: [f64; 3]| {
            moment.iter_mut().zip(cross(at, along)).for_each(|(m, t)| *m += t / 2.0);
        };
        for level in &self.levels {
            for (square, [x, y]) in level.squares.iter().enumerate() {
                let [column, row] = self.middle(square);
                add([column, row, level.depth], [f64::from(*x), f64::from(*y), 0.0]);
            }
        }
        for Upright { at, depths, amps } in &self.upright {
            let middle = (depths[0] + depths[1]) / 2.0;
            add([at[0], at[1], middle], [0.0, 0.0, amps * (depths[1] - depths[0])]);
        }
        moment
    }
}

/// How long a direction in space is.
pub(crate) fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|m| m * m).sum::<f64>().sqrt()
}

pub(super) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

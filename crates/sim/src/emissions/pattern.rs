//! Which way a loop radiates.
//!
//! A loop much smaller than a wavelength has the field of a magnetic dipole: nothing along the axis of its moment, and
//! the same all round it, falling off with the sine of the angle to that axis (C. A. Balanis, *Antenna Theory*, 3rd
//! ed., Wiley 2005, §5.2). That holds for the electric field at any distance, not only far away. So every small loop
//! has the same doughnut, and the layout decides which way that lies and how strong it is.

use crate::loops::length;

/// The doughnut of a loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pattern {
    /// Along the moment, one long: x and y as on the board, and down into it. It points up or level.
    pub axis: [f64; 3],
}

impl Pattern {
    /// From the moment of a loop. `None` if it has none.
    pub fn of(moment: [f64; 3]) -> Option<Self> {
        let long = length(moment);
        // The field is the same with the current turned round, so one of the two ways is enough.
        let by = if moment[2] > 0.0 { -1.0 } else { 1.0 } / long;
        (long > 0.0).then(|| Self {
            axis: moment.map(|m| m * by),
        })
    }

    /// The field towards a direction, as a share of that where it is strongest.
    pub fn towards(&self, way: [f64; 3]) -> f64 {
        let along: f64 = self.axis.iter().zip(way).map(|(a, w)| a * w).sum();
        (1.0 - (along / length(way)).powi(2)).max(0.0).sqrt()
    }

    /// How far the axis leans from straight up, in degrees up to 90.
    pub fn lean(&self) -> f64 {
        (-self.axis[2]).clamp(0.0, 1.0).acos().to_degrees()
    }

    /// Which way on the board the axis leans, in degrees up to 360, counted from right to up as the board is seen from
    /// above.
    pub fn heading(&self) -> f64 {
        (-self.axis[1]).atan2(self.axis[0]).to_degrees().rem_euclid(360.0)
    }
}

//! Places on a board whose temperature is asked about or was measured, and what they have in common.
//!
//! Cooling, copper, laminate and plating are taken to be off alike all over the board. What is not known of a part, the last
//! of the shares, is off alike only in so far as the heat takes the same way. It goes from the chip into the board, outwards
//! from there and into the air, one resistance after the other, so of the way from the warmer of two places the cooler one
//! has as much as its rise is of the other's. onsemi's board of docs/SIMULATION.md has thermocouples at eight distances from
//! its part. They stay inside their ranges with this, and do not when all of it is shared. No source we have measured both a
//! chip and the board round it.

use super::doubt::Shares;
use crate::mesh::Xy;

/// What is asked about, or was measured.
#[derive(Clone)]
pub(super) struct Place {
    pub shares: Shares,
    /// Without one, no part warms it.
    pub on: Option<OnWay>,
}

impl Place {
    /// How this place and another vary together, by what is not known of either.
    pub fn varies_with(&self, other: &Self) -> f64 {
        let part = self.on.zip(other.on).map_or(0.0, |(a, b)| a.shared(&b));
        let board: f64 = (0..5).map(|k| self.shares[k] * other.shares[k]).sum();
        board + part * self.shares[5] * other.shares[5]
    }
}

/// Where a place is on the way of the heat from the parts to the air.
#[derive(Clone, Copy)]
pub(super) struct OnWay {
    rise: f64,
    /// The nearest part that gives off heat.
    part: usize,
    /// 1 at that part, and falling to 0 half-way to the next one.
    near: f64,
}

impl OnWay {
    /// `heated` is where the parts are that give off heat.
    pub fn new(rise: f64, at: Xy, heated: &[Xy]) -> Option<Self> {
        let mut nearest = [(f64::INFINITY, 0); 2];
        for (part, p) in heated.iter().enumerate() {
            let away = (p[0] - at[0]).hypot(p[1] - at[1]);
            if away < nearest[0].0 {
                nearest = [(away, part), nearest[0]];
            } else if away < nearest[1].0 {
                nearest[1] = (away, part);
            }
        }
        let [(own, part), (next, _)] = nearest;
        let near = 1.0 - own / next.max(f64::MIN_POSITIVE);
        (own.is_finite() && rise > 0.0).then_some(Self { rise, part, near })
    }

    /// How much of what is not known of the part two places have in common.
    fn shared(&self, other: &Self) -> f64 {
        if self.part != other.part {
            return 0.0;
        }
        self.near * other.near * self.rise.min(other.rise) / self.rise.max(other.rise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places round one part have the more in common the more alike their rises, and those round another nothing.
    #[test]
    fn places_share_the_part_that_warms_them() {
        let heated = [[0.0, 0.0], [40.0, 0.0]];
        let on = |rise, x| OnWay::new(rise, [x, 0.0], &heated).unwrap();
        let hot = on(50.0, 0.0);
        assert_eq!(hot.shared(&hot), 1.0);
        assert_eq!(hot.shared(&on(25.0, 10.0)), 0.5 * (1.0 - 10.0 / 30.0));
        assert!(hot.shared(&on(25.0, 19.999)) < 1e-3);
        assert_eq!(hot.shared(&on(50.0, 40.0)), 0.0);
        // Alone on the board, a part has all of it to itself.
        let alone = |rise, x| OnWay::new(rise, [x, 0.0], &heated[..1]).unwrap();
        assert_eq!(alone(50.0, 1.0).shared(&alone(25.0, 30.0)), 0.5);
        assert!(OnWay::new(50.0, [0.0; 2], &[]).is_none() && OnWay::new(0.0, [0.0; 2], &heated).is_none());
    }
}

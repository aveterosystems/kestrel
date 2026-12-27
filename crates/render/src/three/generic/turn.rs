//! Which way a package lies on its footprint: quarter turns between the two.

use std::ops::Neg;

/// How many quarter turns, anticlockwise from above, bring the package onto the footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Turn(pub u8);

impl Turn {
    /// One quarter turn, or none.
    pub fn quarter(turned: bool) -> Self {
        Self(u8::from(turned))
    }

    /// Brings the front of the package, its negative y, to the side of the footprint that lies this way.
    pub fn facing(side: [i8; 2]) -> Self {
        Self((0..4).find(|t| Self(*t).out([0, -1]) == side).unwrap_or(0))
    }

    /// From the package to the footprint.
    pub fn out<T: Neg<Output = T>>(self, [x, y]: [T; 2]) -> [T; 2] {
        match self.0 % 4 {
            0 => [x, y],
            1 => [-y, x],
            2 => [-x, -y],
            _ => [y, -x],
        }
    }

    /// From the footprint to the package.
    pub fn back<T: Neg<Output = T>>(self, at: [T; 2]) -> [T; 2] {
        Self(4 - self.0 % 4).out(at)
    }
}

#[test]
fn back_undoes_out() {
    for quarters in 0..4 {
        let turn = Turn(quarters);
        assert_eq!(turn.back(turn.out([1.0, 2.0])), [1.0, 2.0]);
    }
    assert_eq!(Turn(1).out([1.0, 0.0]), [0.0, 1.0]);
    assert_eq!(Turn::facing([1, 0]).out([0, -1]), [1, 0]);
}

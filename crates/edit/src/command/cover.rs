//! Changing what closes the holes of vias, all of it or one way at a time.

use ecad_model::Cover;

/// One way of closing a hole. Sides are 0 for the top and 1 for the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverPart {
    Tented(usize),
    Covered(usize),
    Plugged(usize),
    Filled,
    Capped,
}

impl CoverPart {
    /// What a cover says of it.
    pub fn of(self, cover: &Cover) -> Option<bool> {
        match self {
            Self::Tented(side) => cover.tented[side.min(1)],
            Self::Covered(side) => cover.covered[side.min(1)],
            Self::Plugged(side) => cover.plugged[side.min(1)],
            Self::Filled => cover.filled,
            Self::Capped => cover.capped,
        }
    }

    /// Gives it another value, and leaves the rest as it is. `None` leaves it to the board.
    pub fn set(self, cover: &mut Cover, to: Option<bool>) {
        let slot = match self {
            Self::Tented(side) => &mut cover.tented[side.min(1)],
            Self::Covered(side) => &mut cover.covered[side.min(1)],
            Self::Plugged(side) => &mut cover.plugged[side.min(1)],
            Self::Filled => &mut cover.filled,
            Self::Capped => &mut cover.capped,
        };
        *slot = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_way_changes_and_the_rest_stays() {
        let mut cover = Cover {
            filled: Some(true),
            ..Cover::default()
        };
        CoverPart::Plugged(1).set(&mut cover, Some(true));
        CoverPart::Capped.set(&mut cover, Some(false));
        assert_eq!(cover.plugged, [None, Some(true)]);
        assert_eq!((cover.filled, cover.capped), (Some(true), Some(false)));
        assert_eq!(CoverPart::Plugged(1).of(&cover), Some(true));
        assert_eq!(CoverPart::Plugged(0).of(&cover), None);
        CoverPart::Filled.set(&mut cover, None);
        assert_eq!(CoverPart::Filled.of(&cover), None);
    }
}

//! How far it is from the copper of one pad to that of another.

use ecad_model::{Pad, Placement};

use crate::solid;

/// The least distance between two pads, in nanometres, as seen from above. Zero when they overlap, whichever layers
/// they are on.
pub fn pad_gap(one: (&Pad, &Placement), other: (&Pad, &Placement)) -> f64 {
    let (one, other) = (solid::pad(one.0, one.1), solid::pad(other.0, other.1));
    let pairs = one.iter().flat_map(|a| other.iter().map(move |b| (a, b)));
    pairs.map(|(a, b)| a.gap(b)).fold(f64::MAX, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{PadShape, Point, mm};

    #[test]
    fn pads_are_as_far_apart_as_their_edges() {
        let place = |x, y| Placement {
            at: Point::mm(x, y),
            angle: 0.0,
        };
        let pad = |shape| Pad {
            shape,
            size: (mm(1.0), mm(2.0)),
            ..Pad::default()
        };
        let (square, round) = (pad(PadShape::Rect), pad(PadShape::Circle));
        let gap = |a: &Pad, b: &Pad, x, y| pad_gap((a, &place(0.0, 0.0)), (b, &place(x, y)));
        assert_eq!(gap(&square, &square, 3.0, 0.0), 2e6);
        // Corner to corner: 3 across and 4 up.
        assert_eq!(gap(&square, &square, 4.0, 6.0), 5e6);
        assert_eq!(gap(&square, &round, 3.0, 0.0), 2e6);
        assert_eq!(gap(&square, &square, 0.2, 0.1), 0.0);
        // One wholly inside the other.
        let small = Pad {
            size: (mm(0.1), mm(0.1)),
            ..square.clone()
        };
        assert_eq!(gap(&square, &small, 0.0, 0.0), 0.0);
    }
}

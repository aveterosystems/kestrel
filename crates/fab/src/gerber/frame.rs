//! From places on the board to the whole numbers in a file.

use std::fmt::Write;

use ecad_model::{Nm, Point};

use crate::options::Options;

/// A place in the file's own unit, with y pointing up.
pub(crate) type Spot = (i64, i64);

/// The origin and the size of a file's unit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    origin: Point,
    pub unit: Nm,
    pub decimals: u32,
}

impl Frame {
    pub(crate) fn new(options: &Options) -> Self {
        let decimals = options.decimals.clamp(5, 6);
        Self {
            origin: options.origin,
            unit: 10i64.pow(6 - decimals),
            decimals,
        }
    }

    /// `None` when it is too far out: readers hold coordinates in 32 bits.
    pub(crate) fn spot(&self, p: Point) -> Option<Spot> {
        let at = (
            self.length(p.x.checked_sub(self.origin.x)?),
            self.length(self.origin.y.checked_sub(p.y)?),
        );
        (i32::try_from(at.0).is_ok() && i32::try_from(at.1).is_ok()).then_some(at)
    }

    pub(crate) fn length(&self, v: Nm) -> i64 {
        (v + v.signum() * self.unit / 2) / self.unit
    }
}

/// Millimetres with no more decimals than it needs.
pub(crate) fn decimal(v: Nm) -> String {
    let mut out = String::new();
    let (whole, part) = (v.unsigned_abs() / 1_000_000, v.unsigned_abs() % 1_000_000);
    let sign = if v < 0 { "-" } else { "" };
    // Writing to a string cannot fail.
    let _ = write!(out, "{sign}{whole}.{part:06}");
    let short = out.trim_end_matches('0').trim_end_matches('.').len();
    out.truncate(short);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Program;

    #[test]
    fn decimals_are_exact() {
        for (v, text) in [
            (0, "0"),
            (1, "0.000001"),
            (-1_500_000, "-1.5"),
            (250_000, "0.25"),
            (30_000_000, "30"),
        ] {
            assert_eq!(decimal(v), text);
        }
    }

    #[test]
    fn y_points_up_and_far_places_are_refused() {
        let program = Program {
            vendor: String::new(),
            name: String::new(),
            version: String::new(),
        };
        let mut options = Options::new("", program);
        options.origin = Point::new(100, 1000);
        assert_eq!(Frame::new(&options).spot(Point::new(105, 1015)), Some((5, -15)));
        options.decimals = 5;
        assert_eq!(Frame::new(&options).spot(Point::new(105, 1015)), Some((1, -2)));
        assert_eq!(Frame::new(&options).spot(Point::new(Nm::MAX, 0)), None);
    }
}

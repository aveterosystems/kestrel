//! Parts that stand up in the wind and stir the smooth layer of air on the board behind them.
//!
//! A single bump does that when Reynolds' number of its height, with the speed of the air at its top, passes 600 (von
//! Doenhoff and Horton, NACA Report 1349, 1958). The stirred air widens behind it by 10.6° on both sides (Schubauer
//! and Klebanoff, NACA Report 1289, 1956).

use ecad_model::{Board, Rect, Side};

use super::body::Body;
use super::model::{BOTTOM, TOP};
use crate::setup::{PartHeat, Setup, WindFrom};

const CRITICAL: f64 = 600.0;
/// The tangent of 10.6°.
const WIDENS: f64 = 0.187;

/// A part as the wind sees it. All in metres.
#[derive(Clone, Debug)]
pub(super) struct Bump {
    /// From the left and upper side of the board, the least and the most.
    x: [f64; 2],
    y: [f64; 2],
    height: f64,
}

/// The parts that stand on the top and on the bottom, as far as their height is known. `around` is the box of the
/// board.
pub(super) fn bumps(board: &Board, setup: &Setup, around: Rect) -> [Vec<Bump>; 2] {
    let mut out = [vec![], vec![]];
    for fp in board.footprints.iter() {
        // A single pad is a test point or a mark, and nothing stands on it.
        if fp.pads.len() < 2 || fp.flags.do_not_fit {
            continue;
        }
        let given = setup.parts.iter().find(|p| p.part == fp.reference());
        let unknown = PartHeat::default();
        let Some(body) = Body::of(board, fp, given.unwrap_or(&unknown)) else {
            continue;
        };
        let at = Rect::around(body.outline.iter().flatten().copied());
        let metres = |from: i64, to: i64, zero: i64| [from - zero, to - zero].map(|v| v as f64 * 1e-9);
        let way = if body.side == Side::Bottom { BOTTOM } else { TOP };
        out[way].push(Bump {
            x: metres(at.min.x, at.max.x, around.min.x),
            y: metres(at.min.y, at.max.y, around.min.y),
            height: body.height,
        });
    }
    out
}

impl Bump {
    /// Where it lies for the wind over a board of `size`: from the side the wind comes from, and across.
    fn seen(&self, from: WindFrom, size: [f64; 2]) -> (f64, [f64; 2]) {
        match from {
            WindFrom::Left => (self.x[0], self.y),
            WindFrom::Right => (size[0] - self.x[1], self.y),
            WindFrom::Top => (self.y[0], self.x),
            WindFrom::Bottom => (size[1] - self.y[1], self.x),
        }
    }

    /// Whether it stirs air of some `speed` and `viscosity` that has come `along` the board so far.
    ///
    /// The speed at its top is that of Pohlhausen's profile in the smooth layer, which is 5.84 √(νx / u) thick.
    fn stirs(&self, along: f64, speed: f64, viscosity: f64) -> bool {
        let thick = 5.84 * (viscosity * along.max(0.0) / speed).sqrt();
        let up = if self.height < thick { self.height / thick } else { 1.0 };
        let there = speed * (2.0 * up - 2.0 * up.powi(3) + up.powi(4));
        there * self.height / viscosity > CRITICAL
    }
}

/// From how far along the board the air is stirred on the line `across` it, for each of those. Infinite where it stays
/// smooth.
pub(super) fn stirred(
    bumps: &[Bump],
    from: WindFrom,
    size: [f64; 2],
    speed: f64,
    viscosity: f64,
    lines: impl Iterator<Item = f64>,
) -> Vec<f64> {
    let seen = bumps.iter().map(|b| (b, b.seen(from, size)));
    let stirring: Vec<_> = seen
        .filter(|(b, (along, _))| b.stirs(*along, speed, viscosity))
        .map(|(_, seen)| seen)
        .collect();
    let first = |line: f64| {
        let behind = |&(along, sides): &(f64, [f64; 2])| {
            let beside = (sides[0] - line).max(line - sides[1]).max(0.0);
            along + beside / WIDENS
        };
        stirring.iter().map(behind).fold(f64::INFINITY, f64::min)
    };
    lines.map(first).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const VISCOSITY: f64 = 15.5e-6;

    /// The parts of Eveloy's board stand 3.775 mm high.
    #[test]
    fn a_high_part_stirs_fast_air_only() {
        let bump = |height| Bump {
            x: [0.02, 0.05],
            y: [0.04, 0.06],
            height,
        };
        let far = |height, speed, line: f64| {
            let lines = std::iter::once(line);
            stirred(&[bump(height)], WindFrom::Left, [0.2, 0.1], speed, VISCOSITY, lines)[0]
        };
        assert_eq!(far(3.775e-3, 4.0, 0.05), 0.02);
        assert_eq!(far(3.775e-3, 2.0, 0.05), f64::INFINITY);
        // Beside the part it takes a while.
        assert!((far(3.775e-3, 4.0, 0.07) - (0.02 + 0.01 / 0.187)).abs() < 1e-9);
        // From the other end the part starts at 0.15 m. There the smooth layer is 4.5 mm thick, and at the top of a part
        // of 2.6 mm the air is slower than the 671 of the free wind.
        let far = |height| {
            let lines = std::iter::once(0.05);
            stirred(&[bump(height)], WindFrom::Right, [0.2, 0.1], 4.0, VISCOSITY, lines)[0]
        };
        assert!((far(5e-3) - 0.15).abs() < 1e-12);
        assert_eq!(far(2.6e-3), f64::INFINITY);
    }
}

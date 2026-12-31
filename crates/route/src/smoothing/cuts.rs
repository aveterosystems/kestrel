//! Corners are cut as wide as people cut them. The least cut makes two turns as any other does, so a track that is as
//! short as it can be round something may come out with nearly a right angle.

use std::f64::consts::SQRT_2;

use ecad_model::{Nm, Point};

use super::jogs::meeting;
use crate::room::Room;
use crate::shape::Path;

/// How long a cut is, in widths of the track. On 31 boards that people laid out it is 3.5 in the middle one.
const CUT: f64 = 3.5;
/// The finest step of the router.
const STEP: Nm = 50_000;

/// The path with each of its right angles, or what is there of a cut, cut as wide as there is room for.
pub(super) fn widely_cut(room: &mut Room, path: &Path, width: Nm) -> Path {
    let wanted = (CUT * width as f64 / SQRT_2) as Nm;
    let mut points = path.points().to_vec();
    for n in 1..points.len() {
        let Some(corner) = Corner::at(&points, n) else { continue };
        let mut cut = wanted.min(corner.most) / STEP * STEP;
        while cut > corner.cut {
            let [a, b] = corner.ends(cut);
            if room.is_clear(a, b) {
                points.splice(n..=corner.last, [a, b]);
                break;
            }
            cut -= STEP;
        }
    }
    Path::through(points)
}

struct Corner {
    /// Where its legs would meet.
    at: Point,
    /// The way that each leg comes from.
    legs: [Point; 2],
    /// How much of each leg is cut off.
    cut: Nm,
    /// Up to the middle of the shorter leg, as the corner at its other end may be cut too.
    most: Nm,
    /// The number of its last point.
    last: usize,
}

impl Corner {
    /// The one that starts at a point of a path. `None` if its legs aren't square to each other.
    fn at(points: &[Point], n: usize) -> Option<Self> {
        let (from, first) = (points[n - 1], points[n]);
        let is_square = |a: Point, b: Point| a.x * b.x + a.y * b.y == 0;
        let next = *points.get(n + 1)?;
        let (at, to, last) = match is_square(first - from, next - first) {
            true => (first, next, n),
            false => {
                let to = *points.get(n + 2)?;
                let at = meeting((from, first), (next, to))?;
                // A leg that goes back from there makes no corner but a bow.
                let is_ahead = |a: Point, b: Point| a.x * b.x + a.y * b.y > 0;
                let is_cut = is_ahead(first - from, at - first) && is_ahead(to - next, next - at);
                (is_cut && is_square(first - from, to - next)).then_some((at, to, n + 1))?
            }
        };
        let long = |leg: Point| leg.x.abs().max(leg.y.abs());
        // Only those along an axis, as others are slants themselves.
        let legs = [from - at, to - at];
        legs.iter().all(|leg| leg.x == 0 || leg.y == 0).then(|| Self {
            at,
            legs,
            cut: long(first - at),
            most: long(legs[0]).min(long(legs[1])) / 2,
            last,
        })
    }

    /// The ends of a cut that takes so much of each leg.
    fn ends(&self, cut: Nm) -> [Point; 2] {
        let to = |leg: Point| self.at + Point::new(leg.x.signum() * cut, leg.y.signum() * cut);
        self.legs.map(to)
    }
}

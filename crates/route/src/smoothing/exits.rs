//! Has a track go straight out of a pad and bend only once it is outside, as P. Salmony's do on the boards of Phil's
//! Lab. Tightening doesn't find that, as it takes the shortest way, which often is a slanted one from the middle of the
//! pad.

use ecad_model::{Nm, Point};

use super::jogs::meeting;
use crate::room::Room;
use crate::search::PadEnd;
use crate::shape::{Corners, Heading, Path};

/// So many legs after the first one or two may be laid anew.
const MOST_LEGS: usize = 3;
/// The finest step of the router.
const STEP: Nm = 50_000;

/// Whether a way that starts in the middle of a pad leaves it straight.
pub(super) fn is_straight(points: &[Point], pad: PadEnd) -> bool {
    let [start, next, ..] = points else { return true };
    let far = pad.reach(Heading::of(*start, *next));
    far.is_some_and(|far| start.distance(*next) >= far as f64)
}

/// The path with its start straight out of a pad, for all ways to do that where there is room.
pub(super) fn straightened(room: &mut Room, path: &Path, pad: PadEnd, width: Nm) -> Vec<Path> {
    let points = path.points();
    let start = points[0];
    let mut all = Vec::new();
    for eighth in 0..8 {
        let way = Heading::of_angle(45.0 * f64::from(eighth));
        let Some(far) = pad.reach(way) else { continue };
        let out = start + way.step((far + width / 2 + STEP - 1) / STEP * STEP);
        for (n, &to) in points.iter().enumerate().skip(1).take(MOST_LEGS) {
            let ways = Corners::FortyFive.ways(out, to).into_iter().flatten();
            let rest = &points[n + 1..];
            all.extend(ways.map(|way| [&[start, out], way.corner.as_slice(), &[to], rest].concat()));
        }
        // The leg that slants stays as it is but for starting further on.
        for n in 1..points.len().saturating_sub(1).min(MOST_LEGS) {
            let slanted = (out, out + (points[n] - points[n - 1]));
            let corner = meeting(slanted, (points[n], points[n + 1]));
            all.extend(corner.map(|corner| [&[start, out, corner], &points[n + 1..]].concat()));
        }
    }
    let new = all.into_iter().map(Path::through);
    let is_new = |leg: &(Point, Point)| !path.legs().any(|old| old == *leg);
    // A short leg between two corners would only be a kink.
    let mut is_good = |(a, b): (Point, Point)| a.distance(b) >= (2 * width) as f64 && room.is_clear(a, b);
    new.filter(|new| new.legs().filter(is_new).all(&mut is_good)).collect()
}

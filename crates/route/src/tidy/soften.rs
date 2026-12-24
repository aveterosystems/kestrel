//! Cuts square corners, which are only left where there was no room for better ones.

use ecad_model::{Nm, Point};

use crate::room::Room;
use crate::shape::{Heading, Path};

pub(super) fn soften(room: &mut Room, path: Path) -> Path {
    let points = path.points();
    let mut out: Vec<Point> = Vec::with_capacity(points.len() + 4);
    for (n, &at) in points.iter().enumerate() {
        let sides = (n > 0).then(|| points[n - 1]).zip(points.get(n + 1).copied());
        let cut = sides.and_then(|(before, after)| cut(room, before, at, after));
        match cut {
            Some((first, second)) => out.extend([first, second]),
            None => out.push(at),
        }
    }
    Path::through(out)
}

/// The two corners that take the place of a square one, as far from it as there is room, up to half of the
/// shorter leg so that the next corner has its share.
fn cut(room: &mut Room, before: Point, at: Point, after: Point) -> Option<(Point, Point)> {
    let (back, on) = (Heading::of(at, before), Heading::of(at, after));
    if (back.turn(on) - 90.0).abs() > 0.1 {
        return None;
    }
    let steps = |to: Point| (to.x - at.x).abs().max((to.y - at.y).abs());
    let mut length: Nm = steps(before).min(steps(after)) / 2;
    while length > 1000 {
        let (first, second) = (at + back.step(length), at + on.step(length));
        if room.is_clear(first, second) {
            return Some((first, second));
        }
        length /= 2;
    }
    None
}

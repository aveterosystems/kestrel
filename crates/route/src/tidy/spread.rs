//! Moves legs off what they pass where there is room to spare.
//!
//! The way found touches the least distance at each corner it goes round. A leg between two corners that turn
//! opposite ways can be moved sideways without making the path longer, so it goes to the middle of the room
//! there is, or as far as is comfortable. A leg that goes round something moves out a little.

use ecad_model::{Nm, Point};

use crate::room::Room;
use crate::shape::{Heading, Path, square_to};

/// How exactly the room on a side is measured, as a share of what is comfortable.
const STEPS: i32 = 5;

pub(super) fn spread(room: &mut Room, path: Path, spare: Nm) -> Path {
    let mut points = path.points().to_vec();
    for n in 1..points.len().saturating_sub(2) {
        let four = [points[n - 1], points[n], points[n + 1], points[n + 2]];
        if let Some((a, b)) = moved_off(room, four, spare) {
            (points[n], points[n + 1]) = (a, b);
        }
    }
    Path::through(points)
}

/// Where the ends of the middle leg go.
fn moved_off(room: &mut Room, four: [Point; 4], spare: Nm) -> Option<(Point, Point)> {
    let side = |sign: f64, room: &mut Room| {
        let is_free = |share: f64, room: &mut Room| {
            shifted(four, sign * share * spare as f64).is_some_and(|new| is_clear(room, four, new))
        };
        if is_free(2.0, room) {
            return 2.0;
        }
        let (mut free, mut blocked) = (0.0, 2.0);
        for _ in 0..STEPS {
            let middle = (free + blocked) / 2.0;
            let to = if is_free(middle, room) { &mut free } else { &mut blocked };
            *to = middle;
        }
        free
    };
    let (left, right) = (side(1.0, room), side(-1.0, room));
    // As much room on both sides as there is, but no more than is comfortable.
    let by = match (left < 1.0, right < 1.0) {
        (false, false) => return None,
        (true, true) => (left - right) / 2.0,
        (true, false) => -((right - left) / 2.0).min(1.0 - left),
        (false, true) => ((left - right) / 2.0).min(1.0 - right),
    };
    // Going further round something makes the path longer, so there it is only half as much.
    let by = if turns_back(four) { by / 2.0 } else { by };
    if by.abs() < 0.05 {
        return None;
    }
    let new = shifted(four, by * spare as f64)?;
    is_clear(room, four, new).then_some(new)
}

/// Whether both corners turn the same way.
fn turns_back([a, b, c, d]: [Point; 4]) -> bool {
    let turn = |a: Point, b: Point, c: Point| {
        let (d, v) = (b - a, c - b);
        (d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128).signum()
    };
    turn(a, b, c) == turn(b, c, d)
}

/// The middle leg moved sideways, with its corners kept on the lines of the legs beside it. `None` when that
/// would use up one of those.
pub(crate) fn shifted([a, b, c, d]: [Point; 4], by: f64) -> Option<(Point, Point)> {
    // The room that is left of the legs beside it, so that no tiny legs remain.
    const LEFT: f64 = 0.25;
    let square = square_to(b, c);
    let slide = |corner: Point, outer: Point| -> Option<Point> {
        let heading = Heading::of(corner, outer);
        let unit = heading.step(1);
        if unit.x != 0 && unit.y != 0 && (corner.x - outer.x).abs() != (corner.y - outer.y).abs() {
            return None;
        }
        // How far one step along the outer leg goes away from the middle one.
        let gain = unit.x as f64 * square.0 + unit.y as f64 * square.1;
        if gain.abs() < 0.1 {
            return None;
        }
        let steps = (by / gain).round() as Nm;
        let whole = (outer.x - corner.x).abs().max((outer.y - corner.y).abs());
        ((steps as f64) < whole as f64 * (1.0 - LEFT)).then(|| corner + heading.step(steps))
    };
    let (before, new) = ((b, c), (slide(b, a)?, slide(c, d)?));
    let is_kept = |new: (Point, Point)| new.0 != new.1 && Heading::of(new.0, new.1) == Heading::of(before.0, before.1);
    Some(new).filter(|&new| is_kept(new))
}

fn is_clear(room: &mut Room, [a, _, _, d]: [Point; 4], (b, c): (Point, Point)) -> bool {
    room.is_clear(b, c) && room.is_clear(a, b) && room.is_clear(c, d)
}

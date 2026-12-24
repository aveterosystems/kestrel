//! Turns corners into arcs.

use ecad_model::{Arc3, Nm, Point, TrackShape};

use crate::room::Room;
use crate::shape::{Heading, Path};

/// An arc uses up to this much of the legs on both sides of it.
const LONGEST: f64 = 1_500_000.0;

/// How often a smaller arc is tried where one does not fit.
const TRIES: usize = 5;

/// The lines and arcs of a path. Corners without room for an arc stay sharp.
pub(crate) fn rounded(room: &mut Room, path: &Path) -> Vec<TrackShape> {
    let points = path.points();
    let mut shapes = Vec::with_capacity(points.len() * 2);
    let Some(mut from) = path.start() else {
        return shapes;
    };
    for corner in points.windows(3) {
        if let Some(arc) = arc(room, corner[0], corner[1], corner[2]) {
            shapes.push(TrackShape::Line {
                start: from,
                end: arc.start,
            });
            shapes.push(TrackShape::Arc(arc));
            from = arc.end;
        } else {
            shapes.push(TrackShape::Line {
                start: from,
                end: corner[1],
            });
            from = corner[1];
        }
    }
    if let Some(end) = path.end().filter(|&end| end != from) {
        shapes.push(TrackShape::Line { start: from, end });
    }
    shapes.retain(|s| !matches!(s, TrackShape::Line { start, end } if start == end));
    shapes
}

fn arc(room: &mut Room, before: Point, at: Point, after: Point) -> Option<Arc3> {
    let (back, on) = (Heading::of(at, before), Heading::of(at, after));
    let turn = 180.0 - back.turn(on);
    if !(1.0..=136.0).contains(&turn) {
        return None;
    }
    let mut length = (at.distance(before).min(at.distance(after)) / 2.0).min(LONGEST);
    for _ in 0..TRIES {
        let arc = tangent(at, back, on, length, turn);
        if room.is_arc_clear(&arc) {
            return Some(arc);
        }
        length /= 2.0;
    }
    None
}

/// The arc that leaves both legs `length` from the corner, in the direction they have there.
fn tangent(at: Point, back: Heading, on: Heading, length: f64, turn: f64) -> Arc3 {
    let along = |heading: Heading| {
        let share = if heading.is_diagonal() {
            std::f64::consts::FRAC_1_SQRT_2
        } else {
            1.0
        };
        at + heading.step((length * share).round() as Nm)
    };
    let (start, end) = (along(back), along(on));
    // From the corner towards the middle of the circle lies the nearest place of the arc.
    let half = (turn / 2.0).to_radians();
    let radius = length / half.tan();
    let to_arc = radius / half.cos() - radius;
    let middle = Point::new((start.x + end.x) / 2, (start.y + end.y) / 2);
    let share = to_arc / at.distance(middle).max(1.0);
    let go = |a: Nm, b: Nm| a + ((b - a) as f64 * share).round() as Nm;
    Arc3 {
        start,
        mid: Point::new(go(at.x, middle.x), go(at.y, middle.y)),
        end,
    }
}

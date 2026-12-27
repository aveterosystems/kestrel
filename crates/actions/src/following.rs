//! Copper areas that reach the edge of the board, such as ground planes, when that edge moves.

use ecad_edit::{Command, Item};
use ecad_model::{Board, MM, Nm, Point, Rect, ShapeKind, Zone};

use crate::kinds::outline::edge;

/// How near the edge a corner counts as drawn up to it. One that is past the edge does as well.
const NEAR: Nm = 2 * MM;

/// Has the areas that reached the edge of the board `before` do so on the board `after`, which has another outline.
/// `None` if there are none, or the edge is where it was.
pub fn areas_follow(before: &Board, after: &Board) -> Option<Command> {
    follow(before, edge(before)?, edge(after)?).map(|(command, _)| command)
}

/// The same between two boxes round the board, with how many areas follow.
pub(crate) fn follow(board: &Board, from: Rect, to: Rect) -> Option<(Command, usize)> {
    let is_free = |zone: &Zone| zone.keepout.is_none() && !zone.teardrop && !zone.locked;
    let areas = board.zones.iter().zip(0..).filter(|(zone, _)| is_free(zone));
    let moved = areas.filter_map(|(zone, n)| {
        let ring = |ring: &Vec<Point>| ring.iter().map(|&corner| moved(corner, from, to)).collect();
        let outline: Vec<Vec<Point>> = zone.outline.iter().map(ring).collect();
        (outline != zone.outline).then_some((Item::Zone(n), ShapeKind::Polygon(outline)))
    });
    let change: Vec<_> = moved.collect();
    let count = change.len();
    let command = Command::Reshape {
        change,
        remove: vec![],
        add: vec![],
    };
    (count > 0).then_some((command, count))
}

fn moved(corner: Point, from: Rect, to: Rect) -> Point {
    let along = |at: Nm, from: (Nm, Nm), to: (Nm, Nm)| match at {
        _ if at <= from.0 + NEAR => at + to.0 - from.0,
        _ if at >= from.1 - NEAR => at + to.1 - from.1,
        _ => at,
    };
    Point::new(
        along(corner.x, (from.min.x, from.max.x), (to.min.x, to.max.x)),
        along(corner.y, (from.min.y, from.max.y), (to.min.y, to.max.y)),
    )
}

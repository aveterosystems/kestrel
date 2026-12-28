//! Copper areas that reach the edge of the board, such as ground planes, when that edge moves.

use ecad_edit::{Command, Item};
use ecad_model::{Board, MM, Nm, Point, Polygon, Rect, ShapeKind, Zone};

use crate::kinds::{areas::over_all, outline::edge};

/// How near the edge a corner counts as drawn up to it. One that is past the edge does as well.
const NEAR: Nm = 2 * MM;

/// Has the areas that reached the edge of the board `before` do so on the board `after`, which has another outline or
/// other cut-outs. `None` if there are none, or the edge is where it was.
pub fn areas_follow(before: &Board, after: &Board) -> Option<Command> {
    follow(before, after).map(|(command, _)| command)
}

/// The same, with how many areas follow.
pub(crate) fn follow(before: &Board, after: &Board) -> Option<(Command, usize)> {
    let (from, to) = (edge(before)?, edge(after)?);
    let whole = over_all(before).map(corners).zip(over_all(after));
    let is_free = |zone: &Zone| zone.keepout.is_none() && !zone.teardrop && !zone.locked;
    let areas = before.zones.iter().zip(0..).filter(|(zone, _)| is_free(zone));
    let moved = areas.filter_map(|(zone, n)| {
        let ring = |ring: &Vec<Point>| ring.iter().map(|&corner| moved(corner, from, to)).collect();
        let outline: Polygon = match &whole {
            // One over the whole board takes on its new shape, round corners and all.
            Some((old, new)) if *old == corners(zone.outline.clone()) => new.clone(),
            _ => zone.outline.iter().map(ring).collect(),
        };
        (corners(outline.clone()) != corners(zone.outline.clone()))
            .then_some((Item::Zone(n), ShapeKind::Polygon(outline)))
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

/// All corners in one order, as KiCad may begin an outline at another one.
fn corners(outline: Polygon) -> Vec<Point> {
    let mut all = outline.concat();
    all.sort_unstable();
    all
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

//! What copper areas a stretch passes: those on the layers next to it, which its return current takes, and those of
//! other nets on its own layer, which it cuts.

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, Rect};
use ecad_rules::shape::twice_area;

use crate::world::World;

/// A stretch is looked at every so many nanometres.
const STEP: f64 = 100_000.0;
/// An area with more than this share of the board is a plane, which tracks can't keep out of.
const PLANE: f64 = 0.5;

/// How long a stretch is without copper of an area on a layer next to its own.
pub(super) fn uncovered(world: &World, layer: LayerId, points: &[Point]) -> f64 {
    let copper: Vec<LayerId> = world.board().copper().collect();
    let at = copper.iter().position(|&other| other == layer).unwrap_or(0);
    let beside = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
    let beside: LayerSet = beside.filter_map(|n| copper.get(n).copied()).collect();
    long_where(points, |at| world.pour_at(at, beside, None).is_none())
}

/// How long a stretch is inside smaller areas that were drawn for other nets, such as a supply.
pub(super) fn through(world: &World, (net, layer): (NetId, LayerId), points: &[Point]) -> f64 {
    let board = world.board();
    let whole = Rect::around(
        board
            .zones
            .iter()
            .flat_map(|zone| zone.outline.iter().flatten().copied()),
    );
    let size = |bounds: Rect| (bounds.max.x - bounds.min.x) as f64 * (bounds.max.y - bounds.min.y) as f64;
    let is_small = |ring: &[Point]| twice_area(ring).abs() / 2.0 <= PLANE * size(whole);
    let reached = Rect::around(points.iter().copied());
    let others = board.zones.iter().filter(|zone| {
        let is_copper = zone.keepout.is_none() && !zone.teardrop;
        let ring = zone.outline.first();
        let is_near =
            ring.is_some_and(|ring| is_small(ring) && Rect::around(ring.iter().copied()).intersects(&reached));
        is_copper && zone.net != net && zone.layers.contains(layer) && is_near
    });
    let rings: Vec<&Vec<Point>> = others.filter_map(|zone| zone.outline.first()).collect();
    if rings.is_empty() {
        return 0.0;
    }
    long_where(points, |at| {
        rings.iter().any(|ring| crate::teardrops::encloses(ring, at))
    })
}

fn long_where(points: &[Point], is_counted: impl Fn(Point) -> bool) -> f64 {
    let leg = |leg: &[Point]| {
        let long = leg[0].distance(leg[1]);
        let steps = (long / STEP).ceil().max(1.0) as Nm;
        let place = |n: Nm| {
            let share = |a: Nm, b: Nm| a + (b - a) * (2 * n + 1) / (2 * steps);
            Point::new(share(leg[0].x, leg[1].x), share(leg[0].y, leg[1].y))
        };
        (0..steps).filter(|&n| is_counted(place(n))).count() as f64 * long / steps as f64
    };
    points.windows(2).map(leg).sum()
}

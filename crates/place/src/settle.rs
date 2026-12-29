//! Puts bodies where nothing overlaps, each as close as can be to where it was wanted.
//!
//! The largest go first, as only little room is left for the last ones, and each takes the closest free place: the
//! greedy step of NTUplace3 (T.-C. Chen et al., IEEE Transactions on CAD 27(7), 2008) without the rows of a chip.

use std::cmp::Reverse;

use ecad_model::{Nm, Point};

use crate::scene::{Scene, Spot};

/// `None` when some body finds no place.
pub(crate) fn settle(scene: &Scene, spots: &[Spot]) -> Option<Vec<Spot>> {
    let mut spots = spots.to_vec();
    let mut order = scene.movable.clone();
    order.sort_by_key(|&b| (Reverse(scene.bodies[b].area as i64), b));
    let mut there: Vec<usize> = (0..scene.bodies.len()).filter(|&b| !scene.bodies[b].moves).collect();
    for body in order {
        let turns = scene.bodies[body].poses.len() as u8;
        // As it is turned, or in any other way when there is no room for that.
        let ways = (0..turns).map(|n| (spots[body].turn + n) % turns);
        let at = spots[body].at;
        spots[body] = ways
            .into_iter()
            .find_map(|turn| closest(scene, body, Spot { at, turn }, &spots, &there))?;
        there.push(body);
    }
    Some(spots)
}

/// Whether nothing overlaps and all is on the board.
pub(crate) fn is_settled(scene: &Scene, spots: &[Spot]) -> bool {
    let all = || 0..scene.bodies.len();
    scene
        .movable
        .iter()
        .all(|&body| scene.fits(body, spots[body], spots, all()))
}

/// The closest place for a body among those in `there`, looked for in ever smaller steps.
pub(crate) fn closest(scene: &Scene, body: usize, wanted: Spot, spots: &[Spot], there: &[usize]) -> Option<Spot> {
    let start = Spot {
        at: scene.on_grid(body, wanted.at),
        ..wanted
    };
    let fits = |spot: Spot| scene.fits(body, spot, spots, there.iter().copied());
    if fits(start) {
        return Some(start);
    }
    let grid = scene.grids[body];
    let around = scene.around(
        body,
        Spot {
            at: Point::ZERO,
            ..wanted
        },
    );
    let size = around.max - around.min;
    let step = |parts: Nm| (size.x.min(size.y) / parts / grid).max(1) * grid;
    let mut steps = [step(4), step(16), step(64)].to_vec();
    steps.dedup();
    let found = steps.into_iter().find_map(|step| on_rings(scene, start, step, fits))?;
    Some(nearer(grid, start.at, found, fits))
}

/// The first place that fits on squares of places round the start, each a step larger than the last.
fn on_rings(scene: &Scene, start: Spot, step: Nm, fits: impl Fn(Spot) -> bool) -> Option<Spot> {
    let bounds = scene.ground.bounds;
    let far = |low: Nm, high: Nm, at: Nm| (at - low).abs().max((high - at).abs());
    let furthest = far(bounds.min.x, bounds.max.x, start.at.x).max(far(bounds.min.y, bounds.max.y, start.at.y));
    (1..=furthest / step + 1).find_map(|ring| {
        let mut places: Vec<Point> = square(ring).map(|p| Point::new(p.x * step, p.y * step)).collect();
        places.sort_by_key(|p| p.x * p.x / 1000 + p.y * p.y / 1000);
        let spot = |by: Point| Spot {
            at: start.at + by,
            ..start
        };
        places.into_iter().map(spot).find(|&spot| fits(spot))
    })
}

/// Back towards the place that was wanted by single steps, as rings are coarse.
fn nearer(grid: Nm, wanted: Point, mut spot: Spot, fits: impl Fn(Spot) -> bool) -> Spot {
    loop {
        let left = wanted - spot.at;
        let steps = [
            Point::new(left.x.signum() * grid, 0),
            Point::new(0, left.y.signum() * grid),
        ];
        let step = |by: Point| Spot {
            at: spot.at + by,
            ..spot
        };
        match steps
            .into_iter()
            .filter(|by| *by != Point::ZERO)
            .map(step)
            .find(|&s| fits(s))
        {
            Some(next) => spot = next,
            None => return spot,
        }
    }
}

/// The places on the rim of a square round the origin.
fn square(ring: Nm) -> impl Iterator<Item = Point> {
    (-ring..ring).flat_map(move |n| {
        [
            Point::new(n, -ring),
            Point::new(ring, n),
            Point::new(-n, ring),
            Point::new(-ring, -n),
        ]
    })
}

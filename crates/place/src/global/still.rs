//! Where nothing that moves can go.

use ecad_model::{Nm, Point, Rect};

use super::density::COUNT;
use crate::scene::{Scene, Spot, area};

/// How much of each square on a side has no room for anything that moves.
pub(super) fn still(scene: &Scene, spots: &[Spot], side: usize) -> Vec<f64> {
    let bounds = scene.ground.bounds;
    let size = bounds.max - bounds.min;
    let corner =
        |x: usize, y: usize| bounds.min + Point::new(size.x * x as Nm / COUNT as Nm, size.y * y as Nm / COUNT as Nm);
    let fixed = (0..scene.bodies.len()).filter(|&b| !scene.bodies[b].moves);
    let taken: Vec<Rect> = fixed
        .flat_map(|b| {
            scene.pose(b, spots[b]).boxes[side]
                .iter()
                .map(move |r| crate::scene::moved(r, spots[b].at))
        })
        .chain(scene.ground.walls[side].iter().copied())
        .collect();
    let share = |n: usize| {
        let (x, y) = (n % COUNT, n / COUNT);
        let square = Rect::around([corner(x, y), corner(x + 1, y + 1)]);
        if !scene.ground.holds(&square) {
            return 1.0;
        }
        let shared = |r: &Rect| {
            let across = (r.max.x.min(square.max.x) - r.min.x.max(square.min.x)).max(0) as f64;
            across * (r.max.y.min(square.max.y) - r.min.y.max(square.min.y)).max(0) as f64
        };
        (taken.iter().map(shared).sum::<f64>() / area(&square).max(1.0)).min(1.0)
    };
    (0..COUNT * COUNT).map(share).collect()
}

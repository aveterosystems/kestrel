//! Whether the parts can fit at all.

use ecad_model::*;

use crate::request::Error;
use crate::scene::{Scene, Spot, area, middle, moved};
use crate::steps::overlaps::closest;

/// Refuses parts that take more than there is, and any that fits nowhere even without the other moving parts.
pub(crate) fn check(scene: &Scene, board: &Board) -> Result<(), Error> {
    let (needed, there) = tightest(scene);
    if needed > there {
        return Err(Error::NoRoom { needed, there });
    }
    let starts = scene.starts();
    let staying: Vec<usize> = (0..scene.bodies.len()).filter(|&b| !scene.bodies[b].moves).collect();
    let at = middle(&scene.ground.bounds);
    for &body in &scene.movable {
        let turns = scene.bodies[body].poses.len() as u8;
        let has_place = |turn| closest(scene, body, Spot { at, turn }, &starts, &staying).is_some();
        if !(0..turns).any(has_place) {
            let part = scene.bodies[body].parts[0].0;
            let name = board.footprints[part as usize].reference().into();
            return Err(Error::NoPlace { part, name });
        }
    }
    Ok(())
}

/// Said when each part fits but not all of them at once.
pub(crate) fn none(scene: &Scene) -> Error {
    let (needed, there) = tightest(scene);
    Error::NoRoom { needed, there }
}

/// What the parts need and what there is, on the side where that is the least.
fn tightest(scene: &Scene) -> (f64, f64) {
    let spots = scene.starts();
    let on_side = |side: usize| {
        let boxes = |moves: bool| {
            let bodies = scene.bodies.iter().zip(&spots);
            let asked = bodies.filter(move |(body, _)| body.moves == moves);
            asked.flat_map(move |(body, spot)| body.poses[0].boxes[side].iter().map(|r| moved(r, spot.at)))
        };
        let taken: Vec<Rect> = boxes(false).collect();
        let needed = boxes(true).map(|r| area(&r)).sum::<f64>();
        (needed, scene.ground.free_area(side, &taken))
    };
    let (top, bottom) = (on_side(0), on_side(1));
    if top.0 - top.1 > bottom.0 - bottom.1 {
        top
    } else {
        bottom
    }
}

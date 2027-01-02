//! The modules: each is laid out by itself, and is one body from then on. Nothing pulls its parts apart again, so each
//! circuit is seen as one on the board.
//!
//! One that is there once also gets shapes that are no wider than its largest part, for a gap that the best doesn't fit
//! into. The placing takes the one that suits the board, as a chip's floor plan does with the ways its cells can lie:
//! L. Stockmeyer, "Optimal orientations of cells in slicing floorplan designs", Information and Control 57(2–3), 1983.

use std::sync::Arc;

use ecad_edit::Command;
use ecad_model::*;
use ecad_rules::Rules;
use rayon::prelude::*;

use crate::request::{Error, Request};
use crate::scene::{Kind, Scene, Spot, Unit, Want, area};
use crate::steps::alike;
use crate::steps::floor_plan::{Places, places};
use crate::steps::parts::{Limit, steps, tries};
use crate::wish::{Need, Wish};

/// How many times a module is laid out.
const SHAPES: usize = 16;
/// What it counts that a circuit is a millimetre wider or taller than it need be.
pub(crate) const COMPACT: f64 = 5.0;
/// What it counts that a circuit is a millimetre wider than it has to be.
pub(crate) const WITHIN: f64 = 50.0;
/// How much finer the grid is inside a circuit, so that parts stand as close as their outlines.
pub(crate) const FINER: i64 = 5;
/// A shape is worth having when it is narrower than the best by a tenth.
const NARROWER: f64 = 0.9;

/// The board with every module in its shape, and each of them one unit.
pub(crate) fn stand(request: &Request, rules: Rules, units: &mut Vec<Unit>, limit: &Limit) -> Result<Rules, Error> {
    let is_free = |part: &u32| units.iter().any(|unit| unit.moves && unit.parts == [*part]);
    let modules = request.wishes.iter().filter_map(|wish| match &wish.need {
        Need::Module(parts) => Some(parts.iter().copied().filter(is_free).collect()),
        _ => None,
    });
    let modules: Vec<Vec<u32>> = modules.filter(|parts: &Vec<u32>| parts.len() > 1).collect();
    // Several of one kind, such as two converters, look the same.
    let sets = alike::sets(rules.board(), modules.clone());
    limit.progress.begin(sets.len() * steps(SHAPES));
    let shapes: Vec<Vec<Places>> = sets
        .par_iter()
        .map(|set| {
            let shapes = shapes(request, &rules, set, limit);
            shapes.iter().map(|shape| alike::copied(shape, set)).collect()
        })
        .collect();
    let most = shapes.iter().map(Vec::len).max().unwrap_or(0);
    let with = |n: usize| -> Result<Rules, Error> {
        let places: Vec<Places> = shapes.iter().filter_map(|shapes| shapes.get(n).cloned()).collect();
        Ok(rules.after(&Command::Place(places.concat()).on(rules.board())?.board))
    };
    let others: Vec<Arc<Rules>> = (1..most).map(|n| with(n).map(Arc::new)).collect::<Result<_, _>>()?;
    for (set, shapes) in sets.iter().zip(&shapes) {
        for parts in set {
            units.retain(|unit| !parts.contains(&unit.parts[0]));
            units.push(Unit {
                parts: parts.clone(),
                moves: true,
                turns: true,
                shapes: others[..shapes.len().max(1) - 1].to_vec(),
            });
        }
    }
    with(0)
}

/// The best shape of the first of some modules that are alike, and those that are narrower.
fn shapes(request: &Request, rules: &Rules, set: &[Vec<u32>], limit: &Limit) -> Vec<Places> {
    let parts = &set[0];
    let mut request = Request {
        grid: request.grid / FINER,
        ..request.clone()
    };
    // Its wires alone leave gaps, as the pins to ground pull nothing.
    request.wishes.push(Wish {
        need: Need::Together(parts.to_vec()),
        weight: COMPACT,
    });
    let own: Vec<Unit> = parts.iter().map(|&part| Unit::of(part)).collect();
    let scene = Scene::of_module(&request, rules, &own);
    let Some(best) = tries(&scene, request.seed, SHAPES, &[], limit, |_| ())
        .into_iter()
        .next()
    else {
        return Vec::new();
    };
    let mut shapes = vec![places(&scene, &best.spots, rules.board())];
    if set.len() > 1 || request.wishes.iter().any(|wish| faces_a_way(&wish.need, parts)) {
        return shapes;
    }
    let mut least = narrow(&scene, &best.spots);
    let largest = scene
        .bodies
        .iter()
        .map(|body| body.poses[0].yard)
        .max_by(|a, b| area(a).total_cmp(&area(b)));
    let size = largest.map_or(Point::ZERO, |yard| yard.max - yard.min);
    for width in [size.x.max(size.y), size.x.min(size.y)] {
        if width as f64 > NARROWER * least as f64 {
            continue;
        }
        let mut request = request.clone();
        let half = Point::new(1_000 * MM, width / 2);
        request.wishes.push(Wish {
            need: Need::Within {
                parts: parts.clone(),
                area: Rect::around([-half, half]),
                firm: true,
            },
            weight: WITHIN,
        });
        let scene = Scene::of_module(&request, rules, &own);
        let found = tries(&scene, request.seed, SHAPES, &[], limit, |_| ());
        let is_wide = |spots: &[Spot]| {
            let is_missed = |want: &Want| matches!(want.kind, Kind::Within { .. }) && want.is_missed(&scene, spots);
            scene.wants.iter().any(is_missed)
        };
        if let Some(found) = found.iter().find(|found| !is_wide(&found.spots)) {
            least = narrow(&scene, &found.spots);
            shapes.push(places(&scene, &found.spots, rules.board()));
        }
    }
    shapes
}

/// Whether a wish says which way one of some parts is to face, which is by the shape that it has now.
fn faces_a_way(need: &Need, parts: &[u32]) -> bool {
    match need {
        Need::Edge { part, .. } | Need::Free { part, .. } | Need::Turned { part, .. } => parts.contains(part),
        _ => false,
    }
}

/// How wide some parts are together, the way they are the narrowest.
fn narrow(scene: &Scene, spots: &[Spot]) -> Nm {
    let around = (0..spots.len())
        .map(|b| scene.around(b, spots[b]))
        .fold(Rect::EMPTY, |all, r| all.union(r));
    let size = around.max - around.min;
    size.x.min(size.y)
}

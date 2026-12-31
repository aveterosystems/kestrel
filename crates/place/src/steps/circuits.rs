//! The modules: each is laid out by itself, and is one body from then on. Nothing pulls its parts apart again, so each
//! circuit is seen as one on the board.

use ecad_edit::Command;
use ecad_rules::Rules;
use rayon::prelude::*;

use crate::request::{Error, Request};
use crate::scene::{Scene, Unit};
use crate::steps::alike;
use crate::steps::floor_plan::{Places, places};
use crate::steps::parts::{Limit, steps, tries};
use crate::wish::{Need, Wish};

/// How many times a module is laid out.
const SHAPES: usize = 16;
/// What it counts that a circuit is a millimetre wider or taller than it need be.
pub(crate) const COMPACT: f64 = 5.0;
/// How much finer the grid is inside a circuit, so that parts stand as close as their outlines.
pub(crate) const FINER: i64 = 5;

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
    let shapes: Vec<Places> = sets
        .par_iter()
        .map(|set| alike::copied(&shaped(request, &rules, &set[0], limit), set))
        .collect();
    let shaped = Command::Place(shapes.concat()).on(rules.board())?.board;
    for parts in modules {
        units.retain(|unit| !parts.contains(&unit.parts[0]));
        units.push(Unit {
            parts,
            moves: true,
            turns: true,
        });
    }
    Ok(rules.after(&shaped))
}

fn shaped(request: &Request, rules: &Rules, parts: &[u32], limit: &Limit) -> Places {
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
    let found = tries(&scene, request.seed, SHAPES, &[], limit, |_| ());
    found
        .first()
        .map_or(Vec::new(), |best| places(&scene, &best.spots, rules.board()))
}

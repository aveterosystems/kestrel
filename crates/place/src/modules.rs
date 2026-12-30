//! The modules: each is laid out by itself, and is one body from then on. Nothing pulls its parts apart again, so each
//! circuit is seen as one on the board.

use ecad_edit::Command;
use ecad_rules::Rules;
use rayon::prelude::*;

use crate::plan::{Places, places};
use crate::request::{Error, Request};
use crate::scene::{Scene, Unit};
use crate::tries::{Limit, steps, tries};
use crate::wish::Need;

/// How many times a module is laid out.
const SHAPES: usize = 16;

/// The board with every module in its shape, and each of them one unit.
pub(crate) fn stand(request: &Request, rules: Rules, units: &mut Vec<Unit>, limit: &Limit) -> Result<Rules, Error> {
    let is_free = |part: &u32| units.iter().any(|unit| unit.moves && unit.parts == [*part]);
    let modules = request.wishes.iter().filter_map(|wish| match &wish.need {
        Need::Module(parts) => Some(parts.iter().copied().filter(is_free).collect()),
        _ => None,
    });
    let modules: Vec<Vec<u32>> = modules.filter(|parts: &Vec<u32>| parts.len() > 1).collect();
    limit.progress.begin(modules.len() * steps(SHAPES));
    let zz = std::time::Instant::now();
    let shapes: Vec<Places> = modules.par_iter().map(|parts| shaped(request, &rules, parts, limit)).collect();
    eprintln!("ZZ shapes {:?}", zz.elapsed());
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
    let request = Request {
        grid: request.grid / 2,
        ..request.clone()
    };
    let own: Vec<Unit> = parts.iter().map(|&part| Unit::of(part)).collect();
    let scene = Scene::of_module(&request, rules, &own);
    let found = tries(&scene, request.seed, SHAPES, &[], limit, |_| ());
    found.first().map_or(Vec::new(), |best| places(&scene, &best.spots, rules.board()))
}

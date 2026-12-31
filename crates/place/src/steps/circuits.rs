//! The modules: each is laid out by itself, and is one body from then on. Nothing pulls its parts apart again, so each
//! circuit is seen as one on the board.

use ecad_edit::Command;
use ecad_rules::Rules;
use rayon::prelude::*;

use crate::request::{Error, Request};
use crate::scene::{Scene, Unit};
use crate::steps::floor_plan::{Places, places};
use crate::steps::parts::{Limit, steps, tries};
use crate::wish::{Need, Wish};

/// How many times a module is laid out.
const SHAPES: usize = 16;
/// What it counts that a circuit is a millimetre wider or taller than it need be.
const COMPACT: f64 = 2.0;

/// The board with every module in its shape, and each of them one unit.
pub(crate) fn stand(request: &Request, rules: Rules, units: &mut Vec<Unit>, limit: &Limit) -> Result<Rules, Error> {
    let is_free = |part: &u32| units.iter().any(|unit| unit.moves && unit.parts == [*part]);
    let modules = request.wishes.iter().filter_map(|wish| match &wish.need {
        Need::Module(parts) => Some(parts.iter().copied().filter(is_free).collect()),
        _ => None,
    });
    let modules: Vec<Vec<u32>> = modules.filter(|parts: &Vec<u32>| parts.len() > 1).collect();
    limit
        .progress
        .begin(modules.len() * steps(crate::zz("shapes", SHAPES as f64) as usize));
    let shapes: Vec<Places> = modules
        .par_iter()
        .map(|parts| shaped(request, &rules, parts, limit))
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
        grid: (request.grid as f64 * crate::zz("grid", 0.5)) as i64,
        ..request.clone()
    };
    // Its wires alone leave gaps, as the pins to ground pull nothing.
    request.wishes.push(Wish {
        need: Need::Together(parts.to_vec()),
        weight: crate::zz("compact", COMPACT),
    });
    let own: Vec<Unit> = parts.iter().map(|&part| Unit::of(part)).collect();
    let scene = Scene::of_module(&request, rules, &own);
    let found = tries(
        &scene,
        request.seed,
        crate::zz("shapes", SHAPES as f64) as usize,
        &[],
        limit,
        |_| (),
    );
    if std::env::var("ZZ_WHY").is_ok() {
        let names: Vec<&str> = parts
            .iter()
            .map(|&p| rules.board().footprints[p as usize].reference())
            .collect();
        let why = |spots: &[crate::scene::Spot]| {
            crate::search::anneal::Anneal::new(
                &scene,
                spots.to_vec(),
                scene.weights,
                1.0,
                crate::search::dice::Dice::new(1, 1),
            )
            .zz_why(&names)
        };
        let score = |spots: &[crate::scene::Spot]| crate::measure::score(&scene, spots);
        let text = std::fs::read_to_string(std::env::var("ZZ_HIS").unwrap()).unwrap();
        let mut his: Places = Vec::new();
        for line in text.lines() {
            let w: Vec<&str> = line.split(' ').collect();
            if let Some(n) = names.iter().position(|n| *n == w[0]) {
                let v = |i: usize| w[i].parse::<f64>().unwrap();
                his.push(ecad_edit::PartPlace {
                    part: parts[n],
                    place: ecad_model::Placement {
                        at: ecad_model::Point::mm(v(1), v(2)),
                        angle: v(3),
                        ..rules.board().footprints[parts[n] as usize].place
                    },
                    side: rules.board().footprints[parts[n] as usize].side,
                });
            }
        }
        let mid = |f: fn(&ecad_edit::PartPlace) -> i64| {
            (his.iter().map(f).min().unwrap() + his.iter().map(f).max().unwrap()) / 2
        };
        let about = ecad_model::Point::new(mid(|p| p.place.at.x), mid(|p| p.place.at.y));
        his.iter_mut().for_each(|p| p.place.at = p.place.at - about);
        let his = crate::steps::floor_plan::spots(&scene, &his);
        let pairs = |spots: &[crate::scene::Spot]| {
            crate::search::anneal::Anneal::new(
                &scene,
                spots.to_vec(),
                scene.weights,
                1.0,
                crate::search::dice::Dice::new(1, 1),
            )
            .zz_why2(&names)
        };
        eprintln!("ZZ PAIRS his {}", pairs(&his));
        eprintln!("ZZ WHY his {:.2} {}", score(&his), why(&his));
        if let Some(best) = found.first() {
            eprintln!("ZZ WHY our {:.2} {}", score(&best.spots), why(&best.spots));
        }
    }
    found
        .first()
        .map_or(Vec::new(), |best| places(&scene, &best.spots, rules.board()))
}

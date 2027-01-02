//! The floor plan: each block is laid out by itself, and then the blocks are placed as wholes. The parts start from
//! there, as one by one they never undo two circuits that got mixed.
//!
//! Chips are planned in the same order, clusters first, then their shapes, then their places: A. B. Kahng,
//! R. Varadarajan and Z. Wang, "RTL-MP: Toward Practical, Human-Quality Chip Planning and Macro Placement", ISPD 2022.

use std::collections::HashSet;

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_rules::{BoardEdge, Rules};
use rayon::prelude::*;

use crate::request::{Error, Request};
use crate::scene::{Scene, Spot, Unit};
use crate::steps::alike::copied;
use crate::steps::parts::{Limit, steps, tries};
use crate::wish::{Need, Wish};

/// How many times a block is laid out by itself.
const SHAPES: usize = 8;
/// How many floor plans are tried, and how many the parts start from.
const PLANS: usize = 16;
const KEPT: usize = 4;

/// How far a part is off for each degree that it is turned otherwise, in nanometres.
const TURNED: f64 = 100_000.0;

/// Where some parts are.
pub(crate) type Places = Vec<PartPlace>;

/// Blocks that get one shape. Most are alone.
pub(crate) type Alike = Vec<Vec<u32>>;

/// The board with every block in its shape, and where the parts are in the best plans. Blocks that are alike become one
/// unit each, so that they stay so.
pub(crate) fn plan(
    request: &Request,
    rules: Rules,
    units: &mut Vec<Unit>,
    limit: &Limit,
) -> Result<(Rules, Vec<Places>), Error> {
    let sets = sets(&request.wishes, units);
    if sets.is_empty() {
        return Ok((rules, Vec::new()));
    }
    let has_alike = sets.iter().any(|set| set.len() > 1);
    let rounds = 1 + usize::from(has_alike);
    limit.progress.begin(sets.len() * steps(SHAPES) + rounds * steps(PLANS));
    let shapes: Vec<Places> = sets
        .par_iter()
        .map(|set| shaped(request, &rules, units, set, limit))
        .collect();
    let shaped = Command::Place(shapes.concat()).on(rules.board())?.board;
    let rules = rules.after(&shaped);
    let rules = match has_alike {
        true => facing_alike(request, rules, units, &sets, limit)?,
        false => rules,
    };
    let whole = joined(units, sets.iter(), false);
    *units = joined(units, sets.iter().filter(|set| set.len() > 1), false);

    let scene = Scene::new(request, &rules, &whole, Some(BoardEdge::new(rules.board())));
    let plans = tries(&scene, request.seed, PLANS, &[], limit, |_| ());
    let best = plans.iter().take(KEPT);
    let plans = best.map(|plan| places(&scene, &plan.spots, rules.board())).collect();
    Ok((rules, plans))
}

/// The board with blocks that are alike turned the way that most of them are in plans that leave it to each.
fn facing_alike(
    request: &Request,
    rules: Rules,
    units: &[Unit],
    sets: &[Alike],
    limit: &Limit,
) -> Result<Rules, Error> {
    let whole = joined(units, sets.iter(), true);
    let scene = Scene::new(request, &rules, &whole, Some(BoardEdge::new(rules.board())));
    let plans = tries(&scene, request.seed, PLANS, &[], limit, |_| ());
    let mut spots = scene.starts();
    for set in sets {
        let is_of_set = |&b: &usize| set.iter().any(|block| block[0] == scene.bodies[b].parts[0].0);
        let bodies: Vec<usize> = scene.movable.iter().copied().filter(is_of_set).collect();
        let so_turned = |turn: u8| {
            let ways = plans
                .iter()
                .take(KEPT)
                .flat_map(|plan| bodies.iter().map(|&b| plan.spots[b].turn));
            ways.filter(|&way| way == turn).count()
        };
        let most = (0..4).rev().max_by_key(|&turn| so_turned(turn)).unwrap_or(0);
        bodies.iter().for_each(|&b| spots[b].turn = most);
    }
    let turned = Command::Place(places(&scene, &spots, rules.board())).on(rules.board())?;
    Ok(rules.after(&turned.board))
}

/// The units with a single one for each block of some sets. `turns` is whether those that are like another may be turned.
fn joined<'a>(units: &[Unit], sets: impl Iterator<Item = &'a Alike> + Clone, turns: bool) -> Vec<Unit> {
    let taken: HashSet<u32> = sets.clone().flatten().flatten().copied().collect();
    let left = units.iter().filter(|unit| !taken.contains(&unit.parts[0])).cloned();
    let block = |parts: &Vec<u32>, turns: bool| Unit {
        parts: parts.clone(),
        moves: true,
        turns,
        shapes: Vec::new(),
    };
    let blocks = sets.flat_map(|set| set.iter().map(move |parts| block(parts, turns || set.len() == 1)));
    left.chain(blocks).collect()
}

/// The blocks to plan with: all of whose parts are free, but for those that belong at the edge.
fn sets(wishes: &[Wish], units: &[Unit]) -> Vec<Alike> {
    let free: HashSet<u32> = units
        .iter()
        .filter(|unit| unit.moves && unit.parts.len() == 1)
        .map(|unit| unit.parts[0])
        .collect();
    let edge = wishes.iter().filter_map(|wish| match wish.need {
        Need::Edge { part, .. } => Some(part),
        _ => None,
    });
    let edge: HashSet<u32> = edge.collect();
    let is_free = |part: &u32| free.contains(part);
    let mut sets: Vec<Alike> = Vec::new();
    for wish in wishes {
        let Need::Alike(channels) = &wish.need else { continue };
        let started: Vec<&Vec<u32>> = channels.iter().filter(|channel| channel.iter().any(is_free)).collect();
        let Some(first) = started.first() else { continue };
        // What stays in one of them is left out of all.
        let kept: Vec<usize> = (0..first.len())
            .filter(|&n| started.iter().all(|channel| is_free(&channel[n])))
            .collect();
        let set: Alike = started
            .iter()
            .map(|channel| kept.iter().map(|&n| channel[n]).collect())
            .collect();
        if set.len() > 1 && !kept.is_empty() {
            sets.push(set);
        }
    }
    let taken: HashSet<u32> = sets.iter().flatten().flatten().copied().collect();
    for wish in wishes {
        let Need::Block(parts) = &wish.need else { continue };
        let inner: HashSet<u32> = parts.iter().filter(|part| !edge.contains(part)).copied().collect();
        // The modules of a block stay as they are. One that reaches out of it isn't of the block alone.
        let is_whole = |unit: &&Unit| unit.moves && unit.parts.iter().all(|part| inner.contains(part));
        let whole = units.iter().filter(is_whole).flat_map(|unit| &unit.parts);
        let whole: Vec<u32> = whole.copied().collect();
        if inner.len() > 1 && whole.len() == inner.len() && whole.iter().all(|part| !taken.contains(part)) {
            sets.push(vec![whole]);
        }
    }
    sets
}

/// The places of the parts of blocks that are alike, laid out by themselves.
fn shaped(request: &Request, rules: &Rules, units: &[Unit], set: &Alike, limit: &Limit) -> Places {
    let own = units.iter().filter(|unit| set[0].contains(&unit.parts[0]));
    let own: Vec<Unit> = own.cloned().collect();
    let scene = Scene::new(request, rules, &own, None);
    let Some(best) = tries(&scene, request.seed, SHAPES, &[], limit, |_| ())
        .into_iter()
        .next()
    else {
        return Vec::new();
    };
    copied(&places(&scene, &best.spots, rules.board()), set)
}

/// Where the parts that move are.
pub(crate) fn places(scene: &Scene, spots: &[Spot], board: &Board) -> Places {
    let places = scene.movable.iter().flat_map(|&b| scene.bodies[b].places(spots[b]));
    let place = |(part, place): (u32, Placement)| PartPlace {
        part,
        place,
        side: board.footprints[part as usize].side,
    };
    places.map(place).collect()
}

/// The spots of a scene where its parts are at some places, for bodies that can be there.
pub(crate) fn spots(scene: &Scene, places: &Places) -> Vec<Spot> {
    let mut spots = scene.starts();
    for &b in &scene.movable {
        let body = &scene.bodies[b];
        let place = |part: u32| places.iter().find(|place| place.part == part).map(|place| place.place);
        let Some(at) = place(body.parts[0].0).map(|place| place.at) else {
            continue;
        };
        let off = |turn: &u8| -> Nm {
            let parts = body.places(Spot { at, turn: *turn });
            let off = |(part, own): (u32, Placement)| {
                let there = place(part).unwrap_or(own);
                let turned = (own.angle - there.angle + 180.0).rem_euclid(360.0) - 180.0;
                (own.at.distance(there.at) + turned.abs() * TURNED) as Nm
            };
            parts.map(off).sum()
        };
        let turn = (0..body.poses.len() as u8).min_by_key(off).unwrap_or(0);
        spots[b] = Spot { at, turn };
    }
    spots
}

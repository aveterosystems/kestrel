//! From a request to layouts.

use std::time::Instant;

use ecad_edit::PartPlace;
use ecad_model::*;
use ecad_rules::{BoardEdge, Rules};

use crate::{fronts, modules};
use crate::layout::Layout;
use crate::measure::{Measures, measured, overlaps};
use crate::plan::{Places, plan, spots};
use crate::prepare;
use crate::request::{Error, Progress, Request};
use crate::room;
use crate::scene::{Scene, Spot, Unit, units};
use crate::tries::{Found, Limit, steps, tries};

/// How much finer the grid gets when the parts don't fit on the one asked for.
const FINER: Nm = 5;

/// Works out places for the parts that move, a few layouts that differ with the best first.
pub fn place(request: &Request, progress: &Progress) -> Result<Vec<Layout>, Error> {
    let layouts = place_all(request, progress);
    // Rows in front of connectors take more room than the same parts by themselves.
    match is_full(&layouts) && request.wishes.iter().any(fronts::is_row) {
        true => place_all(&fronts::without_rows(request), progress),
        false => layouts,
    }
}

fn place_all(request: &Request, progress: &Progress) -> Result<Vec<Layout>, Error> {
    let board = request.rules.board();
    prepare::check(board, &request.wishes)?;
    let limit = Limit {
        progress,
        until: request.time.and_then(|time| Instant::now().checked_add(time)),
    };
    let edge = BoardEdge::new(board);
    if edge.contains(Point::ZERO).is_none() || !edge.is_whole() {
        return Err(Error::NoOutline);
    }
    let mut units = units(request, &edge);
    if !units.iter().any(|unit| unit.moves) {
        return Err(Error::NothingToMove);
    }
    let moving = units.iter().enumerate().filter(|(_, unit)| unit.moves);
    let moving = moving
        .flat_map(|(n, unit)| unit.parts.iter().map(move |&part| (part, n)))
        .collect();
    let rules = prepare::sides_and_turns(request, &moving)?;
    let (rules, stay) = fronts::stand(request, rules, &mut units)?;
    progress.begin(steps(request.tries));
    let finer = Request {
        grid: request.grid / FINER,
        ..request.clone()
    };
    // On a board with hardly any room, half a step of the grid is more than there is between two parts.
    let scene = Scene::new(request, &rules, &units, Some(edge));
    let request = match scene.spare.least() < request.grid / 2 {
        true => &finer,
        false => request,
    };
    let rules = modules::stand(request, rules, &mut units, &limit)?;
    let (rules, plans) = plan(request, rules, &mut units, &limit)?;
    let mut layouts = search(request, &rules, &units, &plans, &stay, &limit);
    if is_full(&layouts) {
        progress.begin(steps(request.tries));
        layouts = search(&finer, &rules, &units, &plans, &stay, &limit);
    }
    // Channels look alike when none is turned. That is given up where they do not fit so.
    if is_full(&layouts) && units.iter().any(|unit| !unit.turns) {
        units.iter_mut().for_each(|unit| unit.turns = true);
        progress.begin(steps(request.tries));
        layouts = search(&finer, &rules, &units, &plans, &stay, &limit);
    }
    layouts
}

fn is_full(layouts: &Result<Vec<Layout>, Error>) -> bool {
    matches!(layouts, Err(Error::NoRoom { .. } | Error::NoPlace { .. }))
}

fn search(
    request: &Request,
    rules: &Rules,
    units: &[Unit],
    plans: &[Places],
    stay: &[PartPlace],
    limit: &Limit,
) -> Result<Vec<Layout>, Error> {
    let board = rules.board();
    let scene = Scene::new(request, rules, units, Some(BoardEdge::new(board)));
    room::check(&scene, board)?;
    let starts: Vec<Vec<Spot>> = plans.iter().map(|places| spots(&scene, places)).collect();
    let progress = limit.progress;
    let laid_out = |found: &Found| layout(request, &scene, rules, stay, found);
    let tell = |found: &Found| laid_out(found).iter().for_each(|layout| progress.offer(layout));
    let zz = std::time::Instant::now();
    let found = tries(&scene, request.seed, request.tries, &starts, limit, tell);
    eprintln!("ZZ tries {:?} {} bodies, found {}", zz.elapsed(), scene.movable.len(), found.len());
    if found.is_empty() {
        return Err(if progress.is_stopped() {
            Error::Stopped
        } else {
            room::none(&scene)
        });
    }
    let kept = different(&scene, &found, request.layouts.max(1));
    let mut layouts: Vec<Layout> = kept.into_iter().map(laid_out).collect::<Result<_, _>>()?;
    layouts.sort_by(|a, b| a.measures.score.total_cmp(&b.measures.score));
    Ok(layouts)
}

fn layout(request: &Request, scene: &Scene, rules: &Rules, stay: &[PartPlace], found: &Found) -> Result<Layout, Error> {
    let board = rules.board();
    let mut places = stay.to_vec();
    for &b in &scene.movable {
        places.extend(scene.bodies[b].places(found.spots[b]).map(|(part, place)| PartPlace {
            part,
            place,
            side: board.footprints[part as usize].side,
        }));
    }
    places.sort_by_key(|place| place.part);
    let mut layout = Layout {
        places,
        measures: Measures::default(),
    };
    let after = rules.after(&layout.command().on(board)?.board);
    layout.measures = measured(&after, &request.wishes);
    let is_moved = |part: u32| layout.places.binary_search_by_key(&part, |place| place.part).is_ok();
    layout.measures.overlaps = overlaps(&after, is_moved);
    Ok(layout)
}

/// The best few of which no two are nearly the same.
fn different<'a>(scene: &Scene, found: &'a [Found], count: usize) -> Vec<&'a Found> {
    let size = scene.ground.bounds.max - scene.ground.bounds.min;
    // Where parts are on average a tenth of the board further on, it is another idea.
    let far = (size.x as f64).hypot(size.y as f64) / 10.0;
    let apart = |a: &Found, b: &Found| {
        let way = |&body: &usize| a.spots[body].at.distance(b.spots[body].at);
        scene.movable.iter().map(way).sum::<f64>() / scene.movable.len().max(1) as f64
    };
    let mut kept: Vec<&Found> = Vec::new();
    for one in found {
        if kept.len() < count && kept.iter().all(|other| apart(one, other) > far) {
            kept.push(one);
        }
    }
    kept
}

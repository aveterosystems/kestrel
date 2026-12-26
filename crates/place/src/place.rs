//! From a request to layouts.

use std::time::Instant;

use ecad_edit::PartPlace;
use ecad_model::*;
use ecad_rules::{BoardEdge, Rules};

use crate::layout::Layout;
use crate::measure::{measured, overlaps};
use crate::prepare;
use crate::request::{Error, Progress, Request};
use crate::scene::{Scene, Spot, area, units};
use crate::tries::{Found, Limit, tries};

/// Works out places for the parts that move, a few layouts that differ with the best first.
pub fn place(request: &Request, progress: &Progress) -> Result<Vec<Layout>, Error> {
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
    let rules = prepare::channels(request, rules, &mut units, &limit)?;
    let scene = Scene::new(request, &rules, &units, Some(edge));
    has_room(&scene)?;
    let tell = |found: &Found| {
        layout(&scene, &rules, found)
            .iter()
            .for_each(|layout| progress.offer(layout))
    };
    let found = tries(&scene, request.seed, request.tries, &limit, tell);
    if found.is_empty() {
        return Err(if progress.is_stopped() {
            Error::Stopped
        } else {
            no_room(&scene)
        });
    }
    let mut layouts: Vec<Layout> = different(&scene, &found, request.layouts.max(1))
        .into_iter()
        .map(|found| layout(&scene, &rules, found))
        .collect::<Result<_, _>>()?;
    layouts.sort_by(|a, b| a.measures.score.total_cmp(&b.measures.score));
    Ok(layouts)
}

fn layout(scene: &Scene, rules: &Rules, found: &Found) -> Result<Layout, Error> {
    let board = rules.board();
    let mut places = Vec::new();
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
        measures: measured(scene, &found.spots, rules),
    };
    let after = rules.after(&layout.command().on(board)?.board);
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

/// Whether the parts could fit if they were of the best shapes.
fn has_room(scene: &Scene) -> Result<(), Error> {
    let (needed, there) = tightest(scene);
    if needed > there {
        Err(Error::NoRoom { needed, there })
    } else {
        Ok(())
    }
}

fn no_room(scene: &Scene) -> Error {
    let (needed, there) = tightest(scene);
    Error::NoRoom { needed, there }
}

/// What the parts need and what there is, on the side where that is the least.
fn tightest(scene: &Scene) -> (f64, f64) {
    let spots: Vec<Spot> = scene.starts();
    let on_side = |side: usize| {
        let boxes = |moves: bool| {
            let bodies = scene
                .bodies
                .iter()
                .zip(&spots)
                .filter(move |(body, _)| body.moves == moves);
            bodies.flat_map(move |(body, spot)| {
                body.poses[0].boxes[side]
                    .iter()
                    .map(|r| crate::scene::moved(r, spot.at))
            })
        };
        let taken: Vec<Rect> = boxes(false).collect();
        (
            boxes(true).map(|r| area(&r)).sum::<f64>(),
            scene.ground.free_area(side, &taken),
        )
    };
    let (top, bottom) = (on_side(0), on_side(1));
    if top.0 - top.1 > bottom.0 - bottom.1 {
        top
    } else {
        bottom
    }
}

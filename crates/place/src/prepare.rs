//! What is settled before anything is placed: sides, turns that are asked for, and channels that are alike.

use std::collections::HashMap;

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_rules::Rules;

use crate::request::{Error, Request};
use crate::scene::{Scene, Spot, Unit};
use crate::tries::{Limit, tries};
use crate::wish::{Need, Wish};

/// The parts of each unit that moves, by the units that hold them.
pub(crate) type Moving = HashMap<u32, usize>;

/// Refuses wishes about what is not there.
pub(crate) fn check(board: &Board, wishes: &[Wish]) -> Result<(), Error> {
    let has_part = |part: &u32| board.footprints.len() > *part as usize;
    for (n, wish) in wishes.iter().enumerate() {
        let need = &wish.need;
        let has_pads = || {
            need.pads()
                .iter()
                .all(|pad| board.footprints[pad.part as usize].pads.len() > pad.pad as usize)
        };
        let is_fit = match need {
            Need::OnSide { side, .. } => *side != Side::Inner,
            Need::Turned { angle, .. } => angle.is_finite(),
            Need::Edge { faces, .. } | Need::Free { faces, .. } => faces.is_finite(),
            Need::Alike(channels) => channels.windows(2).all(|two| two[0].len() == two[1].len()),
            _ => true,
        };
        if !need.parts().iter().all(has_part) || !has_pads() || !is_fit || !wish.weight.is_finite() {
            return Err(Error::BadWish(n));
        }
    }
    Ok(())
}

/// The rules of the board with the moving parts on the sides and at the angles that are asked for.
pub(crate) fn sides_and_turns(request: &Request, moving: &Moving) -> Result<Rules, Error> {
    let board = request.rules.board();
    let mut wanted: HashMap<u32, PartPlace> = HashMap::new();
    let mut change = |part: u32, how: &dyn Fn(&mut PartPlace)| {
        if moving.contains_key(&part) {
            let f = &board.footprints[part as usize];
            let now = PartPlace {
                part,
                place: f.place,
                side: f.side,
            };
            how(wanted.entry(part).or_insert(now));
        }
    };
    let needs = || request.wishes.iter().map(|wish| &wish.need);
    let one_side = needs().filter_map(|need| match need {
        Need::OnSide { part, side } => Some((*part, *side)),
        _ => None,
    });
    let asked: HashMap<u32, Side> = one_side.collect();
    asked
        .iter()
        .for_each(|(&part, &side)| change(part, &|to| to.side = side));
    for need in needs() {
        let Need::SameSide(parts) = need else { continue };
        // The others follow one that stays, or else one that is asked to be on a side.
        let leads = |part: &&u32| !moving.contains_key(part);
        let first = parts
            .iter()
            .find(leads)
            .or(parts.iter().find(|part| asked.contains_key(part)));
        let Some(first) = first.or(parts.first()) else { continue };
        let own = board.footprints[*first as usize].side;
        let side = asked
            .get(first)
            .filter(|_| moving.contains_key(first))
            .copied()
            .unwrap_or(own);
        parts.iter().for_each(|&part| change(part, &|to| to.side = side));
    }
    for wish in &request.wishes {
        if let Need::Turned { part, angle } = wish.need {
            change(part, &|to| to.place.angle = angle);
        }
    }
    let mut places: Vec<PartPlace> = wanted.into_values().collect();
    places.sort_by_key(|place| place.part);
    Ok(request.rules.after(&Command::Place(places).on(board)?.board))
}

/// Lays out the first of the channels that are alike by itself, gives the others the same shape, and makes one unit
/// of each.
pub(crate) fn channels(request: &Request, rules: Rules, units: &mut Vec<Unit>, limit: &Limit) -> Result<Rules, Error> {
    let mut rules = rules;
    for wish in &request.wishes {
        let Need::Alike(channels) = &wish.need else { continue };
        let is_free = |part: &u32| units.iter().any(|unit| unit.moves && unit.parts == [*part]);
        // One that is partly fixed cannot look like the others.
        let whole = |channel: &&Vec<u32>| !channel.is_empty() && channel.iter().all(is_free);
        let free: Vec<&Vec<u32>> = channels.iter().filter(whole).collect();
        let Some(shape) = free.first().and_then(|first| shape(request, &rules, first, limit)) else {
            continue;
        };
        let placed = Command::Place(copies(rules.board(), &free, &shape))
            .on(rules.board())?
            .board;
        rules = rules.after(&placed);
        units.retain(|unit| !free.iter().any(|channel| channel.contains(&unit.parts[0])));
        units.extend(free.iter().map(|channel| Unit {
            parts: channel.to_vec(),
            moves: true,
            turns: false,
        }));
    }
    Ok(rules)
}

/// Where the parts of a channel go when nothing else is there.
fn shape(request: &Request, rules: &Rules, channel: &[u32], limit: &Limit) -> Option<Vec<Placement>> {
    let own: Vec<Unit> = channel.iter().map(|&part| Unit::of(part)).collect();
    let scene = Scene::new(request, rules, &own, None);
    let best = tries(&scene, request.seed, 4, limit, |_| ()).into_iter().next()?;
    Some(placements(&scene, &best.spots))
}

/// Every channel in the shape of the first, with its first part where that is now.
fn copies(board: &Board, channels: &[&Vec<u32>], shape: &[Placement]) -> Vec<PartPlace> {
    let mut places = Vec::new();
    for channel in channels {
        let by = board.footprints[channel[0] as usize].place.at - shape[0].at;
        for ((&part, &like), place) in channel.iter().zip(channels[0]).zip(shape) {
            places.push(PartPlace {
                part,
                place: Placement {
                    at: place.at + by,
                    angle: place.angle,
                },
                side: board.footprints[like as usize].side,
            });
        }
    }
    places
}

/// Where the part of each body is, for bodies of one part.
fn placements(scene: &Scene, spots: &[Spot]) -> Vec<Placement> {
    let bodies = scene.bodies.iter().zip(spots);
    bodies
        .filter_map(|(body, &spot)| body.places(spot).next())
        .map(|(_, place)| place)
        .collect()
}

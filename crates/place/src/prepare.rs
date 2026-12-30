//! What is settled before anything is placed: sides, and turns that are asked for.

use std::collections::HashMap;

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_rules::Rules;

use crate::request::{Error, Request};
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
            Need::Edge { faces, .. } | Need::Free { faces, .. } | Need::InFront { faces, .. } => faces.is_finite(),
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

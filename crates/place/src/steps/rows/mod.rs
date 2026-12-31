//! The small parts at the pins of a connector, square in front of them. There is one good place for each, so it isn't
//! searched for, and connectors that are the same look the same.
//!
//! So does P. Salmony on the boards of Phil's Lab: what guards a line stands next to the connector, and what the line
//! goes through behind that.
//!
//! - `standing`: where each part of a row stands, and which way round
//! - `beside`: parts beside each other, each as close as can be to where it wants to be

mod beside;
mod standing;

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_rules::{BoardEdge, Rules};

use crate::measure::clashes;
use crate::request::{Error, Request};
use crate::scene::{Body, Unit, moved};
use crate::wish::{Need, PadRef, Row, Wish};
use standing::in_front;

/// The board with these parts in front of their connectors, each now one with it. Also the places of those whose
/// connector stays, as nothing else tells where they went.
pub(crate) fn stand(request: &Request, rules: Rules, units: &mut Vec<Unit>) -> Result<(Rules, Vec<PartPlace>), Error> {
    let mut rules = rules;
    let mut stay = Vec::new();
    for wish in &request.wishes {
        let Need::InFront { part, faces, rows } = &wish.need else {
            continue;
        };
        let Some(own) = units.iter().position(|unit| unit.parts.contains(part)) else {
            continue;
        };
        let side = rules.board().footprints[*part as usize].side;
        let is_free = |pad: &PadRef| {
            let is_alone = |unit: &Unit| unit.moves && unit.parts == [pad.part];
            units.iter().any(is_alone) && rules.board().footprints[pad.part as usize].side == side
        };
        let free = |row: &Row| Row {
            parts: row.parts.iter().copied().filter(is_free).collect(),
            ..*row
        };
        let mut rows: Vec<Row> = rows.iter().map(free).collect();
        // What has something in its way finds a place like any other part.
        let places = loop {
            let places = in_front(&rules, *part, *faces, &rows);
            let after = rules.after(&Command::Place(places.clone()).on(rules.board())?.board);
            let is_new = |n: u32| places.iter().any(|place| place.part == n);
            let is_loose = |n: u32| !is_new(n) && units.iter().any(|unit| unit.moves && unit.parts.contains(&n));
            let clashes = clashes(&after, is_new).into_iter();
            let firm = clashes.filter(|(a, b)| !is_loose(*a) && !b.is_some_and(is_loose));
            let mut wrong: Vec<u32> = firm
                .flat_map(|(a, b)| [Some(a), b])
                .flatten()
                .filter(|n| is_new(*n))
                .collect();
            // Where a connector goes that isn't on the board yet, its rows go too.
            if !units[own].moves {
                let over = places.iter().filter(|place| is_over_the_edge(&after, place.part));
                wrong.extend(over.map(|place| place.part));
            }
            if wrong.is_empty() {
                rules = after;
                break places;
            }
            rows.iter_mut()
                .for_each(|row| row.parts.retain(|pad| !wrong.contains(&pad.part)));
        };
        if !units[own].moves {
            stay.extend(places.iter().copied());
        }
        units[own].parts.extend(places.iter().map(|place| place.part));
        let taken = |unit: &Unit| unit.parts.len() == 1 && places.iter().any(|place| place.part == unit.parts[0]);
        units.retain(|unit| !taken(unit));
    }
    Ok((rules, stay))
}

fn is_over_the_edge(rules: &Rules, part: u32) -> bool {
    let body = Body::new(rules, &[part], true, true);
    let Rect { min, max } = moved(&body.poses[0].yard, body.start.at);
    let edge = BoardEdge::new(rules.board());
    [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)]
        .into_iter()
        .any(|corner| edge.contains(corner) == Some(false))
}

pub(crate) fn is_row(wish: &Wish) -> bool {
    matches!(&wish.need, Need::InFront { rows, .. } if !rows.is_empty())
}

/// The same request with nothing in front of connectors. The wishes keep their numbers.
pub(crate) fn without_rows<'a>(request: &Request<'a>) -> Request<'a> {
    let mut request = request.clone();
    for wish in &mut request.wishes {
        if let Need::InFront { rows, .. } = &mut wish.need {
            rows.clear();
        }
    }
    request
}

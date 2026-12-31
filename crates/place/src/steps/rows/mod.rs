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

use std::collections::BTreeSet;

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_rules::{BoardEdge, Rules};

use crate::measure::clashes;
use crate::request::{Error, Request};
use crate::scene::{Body, Unit, moved};
use crate::wish::{Need, PadRef, Row, Wish};
use standing::in_front;

/// So far, in steps like that, the rows at the end of a row of pins may go along the connector for more room.
const FURTHEST_ASIDE: Nm = 10 * MM;
const ASIDE: usize = 500_000;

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
        let is_loose = |n: u32| units.iter().any(|unit| unit.moves && unit.parts.contains(&n));
        // Where a connector goes that isn't on the board yet, its rows go too.
        let stays = !units[own].moves;
        let tried = |rows: &[Row], aside: Nm| {
            let places = in_front(&rules, *part, *faces, rows, aside as f64);
            let after = rules.after(&Command::Place(places.clone()).on(rules.board())?.board);
            let wrong = in_the_way(&after, &places, &is_loose, stays);
            Ok::<_, Error>((places, after, wrong))
        };
        // All of them together go further along the connector before one alone goes elsewhere.
        let mut aside = (usize::MAX, 0);
        for step in (0..=FURTHEST_ASIDE).step_by(ASIDE) {
            aside = aside.min((tried(&rows, step)?.2.len(), step));
            if aside.0 == 0 {
                break;
            }
        }
        // What still has something in its way finds a place like any other part.
        let places = loop {
            let (places, after, wrong) = tried(&rows, aside.1)?;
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

/// Those of the new parts that are too close to something that isn't placed after them, and over the edge of the board if
/// their connector `stays`.
fn in_the_way(after: &Rules, places: &[PartPlace], is_loose: &dyn Fn(u32) -> bool, stays: bool) -> BTreeSet<u32> {
    let is_new = |n: u32| places.iter().any(|place| place.part == n);
    let is_loose = |n: u32| !is_new(n) && is_loose(n);
    let clashes = clashes(after, is_new).into_iter();
    let firm = clashes.filter(|(a, b)| !is_loose(*a) && !b.is_some_and(is_loose));
    let over = places.iter().map(|place| place.part);
    let over = over.filter(|part| stays && is_over_the_edge(after, *part));
    firm.flat_map(|(a, b)| [Some(a), b])
        .flatten()
        .filter(|n| is_new(*n))
        .chain(over)
        .collect()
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

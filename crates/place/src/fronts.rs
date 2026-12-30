//! The small parts at the pins of a connector, square in front of them. There is one good place for each, so it isn't
//! searched for, and connectors that are the same look the same.
//!
//! So does P. Salmony on the boards of Phil's Lab: what guards a line stands next to the connector, and what the line
//! goes through behind that, each part along its line.

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_rules::shape::pad_centre;
use ecad_rules::{BoardEdge, Rules};

use crate::measure::clashes;
use crate::request::{Error, Request};
use crate::scene::{Body, Unit, moved, reach, way};
use crate::wish::{Need, PadRef, Wish};

/// Between the connector and the parts, and between two rows of them.
const GAP: Nm = 100_000;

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
        let rows = rows.iter().map(|row| row.iter().copied().filter(is_free).collect());
        let mut rows: Vec<Vec<PadRef>> = rows.collect();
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
                .for_each(|row| row.retain(|pad| !wrong.contains(&pad.part)));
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

/// The parts of each row beside each other, each as close to its pin as the others let it.
fn in_front(rules: &Rules, connector: u32, faces: f64, rows: &[Vec<PadRef>]) -> Vec<PartPlace> {
    let board = rules.board();
    let own = &board.footprints[connector as usize];
    let out = way(faces + own.place.angle);
    let along = (-out.1, out.0);
    let on = |p: Point, way: (f64, f64)| p.x as f64 * way.0 + p.y as f64 * way.1;
    let yard = |part: u32| {
        let body = Body::new(rules, &[part], true, true);
        moved(&body.poses[0].yard, body.start.at)
    };
    let front = yard(connector);
    let middle = Point::new((front.min.x + front.max.x) / 2, (front.min.y + front.max.y) / 2);
    let mut depth = on(middle, out) + reach(&front, out) + GAP as f64;
    let mut places = Vec::new();
    for row in rows {
        let mut standing: Vec<Standing> = Vec::new();
        for &PadRef { part, pad } in row {
            let f = &board.footprints[part as usize];
            let (near, net) = (pad_centre(&f.pads[pad as usize], &f.place), f.pads[pad as usize].net);
            let far = f.pads.iter().enumerate().find(|(n, _)| *n != pad as usize);
            let Some((_, far)) = far else { continue };
            let pins = own.pads.iter().filter(|pin| pin.net == net);
            let pins = pins.map(|pin| pad_centre(pin, &own.place));
            // Of several pins with its net it is at the one in front.
            let Some(pin) = pins.max_by(|a, b| on(*a, out).total_cmp(&on(*b, out))) else {
                continue;
            };
            let runs = pad_centre(far, &f.place) - near;
            let turns = (0..4).map(|turn| 90.0 * f64::from(turn));
            let Some(turn) = turns.max_by(|a, b| on(runs.rotated(*a), out).total_cmp(&on(runs.rotated(*b), out)))
            else {
                continue;
            };
            let seen = |p: Point| (p - f.place.at).rotated(turn);
            let yard = yard(part);
            let yard = Rect::around([seen(yard.min), seen(yard.max)]);
            let middle = Point::new((yard.min.x + yard.max.x) / 2, (yard.min.y + yard.max.y) / 2);
            standing.push(Standing {
                part,
                angle: (f.place.angle + turn).rem_euclid(360.0),
                wants: on(pin, along) - on(seen(near), along) + on(middle, along),
                middle,
                half: (reach(&yard, along), reach(&yard, out)),
            });
        }
        if standing.is_empty() {
            continue;
        }
        standing.sort_by(|a, b| a.wants.total_cmp(&b.wants));
        let deepest = standing.iter().map(|one| one.half.1).fold(0.0, f64::max);
        for (one, at) in standing.iter().zip(beside_each_other(&standing)) {
            // Their near sides are in line.
            let deep = depth + one.half.1;
            let to = |a: f64, b: f64| (a * along.0 + b * out.0, a * along.1 + b * out.1);
            let to = to(at - on(one.middle, along), deep - on(one.middle, out));
            places.push(PartPlace {
                part: one.part,
                place: Placement {
                    at: Point::new(to.0.round() as Nm, to.1.round() as Nm),
                    angle: one.angle,
                },
                side: own.side,
            });
        }
        depth += 2.0 * deepest + GAP as f64;
    }
    places
}

/// A part as it is to be turned, with its place at the origin.
struct Standing {
    part: u32,
    angle: f64,
    /// Where its middle would be along the row by itself.
    wants: f64,
    middle: Point,
    /// Half its size along the row and away from the connector.
    half: (f64, f64),
}

/// Places along a row for parts in the order of their pins, with the least sum of squares of how far each is off. Those
/// that would overlap are taken together at the mean of what they want: M. Ayer et al., "An Empirical Distribution
/// Function for Sampling with Incomplete Information", Annals of Mathematical Statistics 26(4), 1955.
fn beside_each_other(row: &[Standing]) -> Vec<f64> {
    // How far each is from the first when all touch.
    let mut from_first = Vec::with_capacity(row.len());
    let mut at = 0.0;
    for (n, one) in row.iter().enumerate() {
        at += if n > 0 {
            row[n - 1].half.0 + one.half.0 + 1.0
        } else {
            0.0
        };
        from_first.push(at);
    }
    let mut groups: Vec<(f64, usize)> = Vec::new();
    for (one, from) in row.iter().zip(&from_first) {
        let mut group = (one.wants - from, 1);
        while let Some(&(mean, count)) = groups.last()
            && mean > group.0
        {
            groups.pop();
            let all = count + group.1;
            group = ((mean * count as f64 + group.0 * group.1 as f64) / all as f64, all);
        }
        groups.push(group);
    }
    let starts = groups
        .iter()
        .flat_map(|&(mean, count)| std::iter::repeat_n(mean, count));
    starts.zip(from_first).map(|(start, from)| start + from).collect()
}

//! How well a placed board meets what its circuit needs.

use std::sync::Arc;

use ecad_connect::{antenna_gap, antenna_room, edge_gap, pad_gap, part_box};
use ecad_model::{Board, Footprint, Nm, Pad, Point, Rect};

use crate::{Ask, Kind, Need, PinName, Spot, part_with};

/// An antenna this close to the edge is at it. The line of the silkscreen round the module stays on the board: it is
/// drawn 0.11 mm beside the body and 0.12 mm wide (KiCad Library Convention F5.1), and parts are placed to a tenth of a
/// millimetre.
const AT_EDGE: f64 = 300_000.0;

/// What a board makes of one need.
#[derive(Clone, Debug, PartialEq)]
pub struct Judgement {
    pub measured: Measured,
    /// Whether that is what was asked for. `None` when nobody gave a figure, and less is better.
    pub met: Option<bool>,
}

/// Lengths are in nanometres and areas in square millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measured {
    /// From pad to pad for [`Ask::Near`] and [`Ask::Apart`], from the part or its antenna to the outline for
    /// [`Ask::Edge`], and from the first part to the furthest one for [`Ask::Together`]. From an antenna that is to be
    /// apart from all it is to the closest copper beside it, and no more than was asked for.
    Gap(f64),
    /// The area that the middles of the pads enclose, and the way round through them.
    Loop {
        area: f64,
        length: f64,
    },
    /// Whether each pad is further from the first than the one before it, and how much longer the way through all of them
    /// is than the straight one to the last.
    Order {
        in_order: bool,
        detour: f64,
    },
    Sides {
        same: bool,
    },
    /// How far the parts reach out of the area that is theirs, by the one that reaches the furthest.
    Outside(f64),
    /// A part or a pin of it is not on the board, or the board has no outline.
    Missing,
}

/// Measures each need on a board, in their order.
pub fn judge(board: &Board, needs: &[Need]) -> Vec<Judgement> {
    needs.iter().map(|need| one(board, need)).collect()
}

fn one(board: &Board, need: &Need) -> Judgement {
    let is_antenna = need.kind == Kind::Antenna;
    let measured = measure(board, &need.ask, is_antenna).unwrap_or(Measured::Missing);
    let met = match (measured, &need.ask) {
        (Measured::Missing, _) => Some(false),
        (Measured::Gap(gap), Ask::Near { limit, .. }) => limit.map(|limit| gap <= limit as f64),
        // The guidelines have an antenna at the edge or over it. A plug may well need its connector further in.
        (Measured::Gap(gap), Ask::Edge { .. }) if is_antenna => Some(gap <= AT_EDGE),
        (Measured::Gap(gap), Ask::Apart { least, .. }) => Some(gap >= *least as f64),
        (Measured::Order { in_order, .. }, _) => Some(in_order),
        (Measured::Sides { same }, _) => Some(same),
        (Measured::Outside(out), Ask::Within { firm, .. }) => (*firm || out <= 0.0).then_some(out <= 0.0),
        _ => None,
    };
    Judgement { measured, met }
}

fn measure(board: &Board, ask: &Ask, is_antenna: bool) -> Option<Measured> {
    let part = |id: &str| board.footprints.get(part_with(board, id)?).map(|f| &**f);
    Some(match ask {
        Ask::Near { what, to, .. } => Measured::Gap(near(part(what.part())?, what, part(&to.part)?, to)?),
        Ask::Loop { pads } => around(&middles(board, pads)?),
        Ask::Order { pads } => along(&middles(board, pads)?),
        Ask::Together { parts } => {
            let (main, others) = parts.split_first()?;
            let main = part(main)?;
            let gaps: Option<Vec<f64>> = others.iter().map(|other| parts_gap(main, part(other)?)).collect();
            Measured::Gap(gaps?.into_iter().fold(0.0, f64::max))
        }
        Ask::Edge { part: id } if is_antenna => Measured::Gap(antenna_gap(board, part(id)?)?),
        Ask::Edge { part: id } => Measured::Gap(edge_gap(board, part(id)?)?),
        Ask::Apart {
            part: id,
            from: None,
            least,
        } if is_antenna => Measured::Gap(antenna_room(board, part_with(board, id)?, *least)?),
        Ask::Apart { part: id, from, .. } => {
            let one = part(id)?;
            let others: Vec<&Footprint> = match from {
                Some(other) => vec![part(other)?],
                None => board
                    .footprints
                    .iter()
                    .map(|f| &**f)
                    .filter(|f| !std::ptr::eq(*f, one))
                    .collect(),
            };
            Measured::Gap(
                others
                    .into_iter()
                    .filter_map(|other| parts_gap(one, other))
                    .fold(f64::MAX, f64::min),
            )
        }
        Ask::Within { parts, area, .. } => {
            let out = |id: &Arc<str>| Some(outside(&part_box(board, part(id)?)?, area));
            let all: Option<Vec<f64>> = parts.iter().map(out).collect();
            Measured::Outside(all?.into_iter().fold(0.0, f64::max))
        }
        Ask::SameSide { parts } => {
            let sides: Option<Vec<_>> = parts.iter().map(|id| Some(part(id)?.side)).collect();
            Measured::Sides {
                same: sides?.windows(2).all(|two| two[0] == two[1]),
            }
        }
    })
}

/// How far a box reaches out of an area, on the side where it does so the most.
fn outside(own: &Rect, area: &Rect) -> f64 {
    let sides = [
        area.min.x - own.min.x,
        area.min.y - own.min.y,
        own.max.x - area.max.x,
        own.max.y - area.max.y,
    ];
    sides.into_iter().fold(0, Nm::max) as f64
}

fn pads<'a>(part: &'a Footprint, number: &'a str) -> impl Iterator<Item = &'a Pad> {
    part.pads.iter().filter(move |pad| *pad.number == *number)
}

/// From a pin, or from the pad of a part that is on the same net, to another pin.
fn near(one: &Footprint, what: &Spot, other: &Footprint, to: &PinName) -> Option<f64> {
    let net = pads(other, &to.number).next()?.net;
    let own: Vec<&Pad> = match what {
        Spot::Pin(pin) => pads(one, &pin.number).collect(),
        Spot::Part(_) => {
            let joined: Vec<&Pad> = one.pads.iter().filter(|pad| pad.net == net).collect();
            // A capacitor behind a resistor shares no net with the pin.
            if joined.is_empty() {
                one.pads.iter().collect()
            } else {
                joined
            }
        }
    };
    let pairs = own
        .into_iter()
        .flat_map(|a| pads(other, &to.number).map(move |b| (a, b)));
    pairs
        .map(|(a, b)| pad_gap((a, &one.place), (b, &other.place)))
        .min_by(f64::total_cmp)
}

fn parts_gap(one: &Footprint, other: &Footprint) -> Option<f64> {
    let pairs = one.pads.iter().flat_map(|a| other.pads.iter().map(move |b| (a, b)));
    pairs
        .map(|(a, b)| pad_gap((a, &one.place), (b, &other.place)))
        .min_by(f64::total_cmp)
}

/// The middle of each pad. Of several with one number it is the one nearest to the pad before it.
fn middles(board: &Board, names: &[PinName]) -> Option<Vec<Point>> {
    let mut out: Vec<Point> = vec![];
    for name in names {
        let part = board.footprints.get(part_with(board, &name.part)?)?;
        let places = pads(part, &name.number).map(|pad| part.place.apply(pad.at));
        let from = out.last().copied();
        out.push(places.min_by(|a, b| {
            let gap = |p: &Point| from.map_or(0.0, |from| from.distance(*p));
            gap(a).total_cmp(&gap(b))
        })?);
    }
    Some(out)
}

fn around(points: &[Point]) -> Measured {
    let next = points.iter().skip(1).chain(points.first());
    let length = points.iter().zip(next).map(|(a, b)| a.distance(*b)).sum();
    Measured::Loop {
        area: hull_area(points),
        length,
    }
}

/// The area inside a string pulled tight around the points. Their order can cross itself, and that would count some of
/// it against the rest.
fn hull_area(points: &[Point]) -> f64 {
    let mut points = points.to_vec();
    points.sort_unstable_by_key(|p| (p.x, p.y));
    points.dedup();
    let turn = |a: Point, b: Point, c: Point| {
        (b.x - a.x) as i128 * (c.y - a.y) as i128 - (b.y - a.y) as i128 * (c.x - a.x) as i128
    };
    let half = |points: &mut dyn Iterator<Item = Point>| {
        let mut side: Vec<Point> = vec![];
        for p in points {
            while side.len() > 1 && turn(side[side.len() - 2], side[side.len() - 1], p) <= 0 {
                side.pop();
            }
            side.push(p);
        }
        side.pop();
        side
    };
    let mut ring = half(&mut points.iter().copied());
    ring.extend(half(&mut points.iter().rev().copied()));
    let twice: i128 = ring
        .iter()
        .zip(ring.iter().skip(1).chain(ring.first()))
        .map(|(a, b)| a.x as i128 * b.y as i128 - b.x as i128 * a.y as i128)
        .sum();
    twice.abs() as f64 / 2e12
}

fn along(points: &[Point]) -> Measured {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Measured::Missing;
    };
    let passed: f64 = points.windows(2).map(|two| two[0].distance(two[1])).sum();
    Measured::Order {
        in_order: points
            .windows(2)
            .all(|two| first.distance(two[0]) < first.distance(two[1])),
        detour: passed - first.distance(*last),
    }
}

#[cfg(test)]
mod tests;

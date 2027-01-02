//! The ways out of the pins of a chip, which only a part that serves the pin may stand in.
//!
//! A row of capacitors and resistors round a chip shuts its signals in: each then needs a via between its pad and the
//! part in front of it. Hand-made boards have the capacitors at the supply pins, and nothing in front of the others.
//! What serves a pin has its own end to it, as the other end would shut the pin in.
//!
//! A chip or connector whose pins lead to the other side needs a via at each, and the vias need room there too. So the
//! ways out of those pins stay free on that side as well, over the pins themselves and to both sides of them.

use std::collections::HashSet;

use ecad_model::*;

use super::wires::poured;
use super::{Body, Spot, is_connector, moved, overlap};

/// Fewer pins than this can be led round what stands in front of them, if there is room for the track.
const MANY: usize = 16;
/// The same for pins that lead to the other side, as each of them needs a via wherever it is led.
const MANY_THROUGH: usize = 6;
/// Tracks go round a part with so many pins, and between those of a smaller one.
const PINS_OF_A_CHIP: usize = 8;
/// How far from the ends of its pins a chip has to be free. A via with its gaps takes up to a millimetre, and a track passes it.
pub(crate) const DEPTH: Nm = 1_500_000;
/// So far from the ends of the few pins of a chip the pads in front of them have to be: a 0.2 mm track with its 0.2 mm gaps,
/// as KiCad's own net class has them.
const TRACK: Nm = 600_000;
/// Pads this close to the side of a chip are along it. Those further in are led out between the others.
const ALONG: Nm = 300_000;

/// How many times more it costs that the wrong end of a part is in front of the pin it serves. It pulls that close itself,
/// and closer than a track gets past.
const WRONG_END: Nm = 3;

struct WayOut {
    net: NetId,
    /// Straight out from the pad for `DEPTH`, for each way that the body can be turned.
    lanes: Vec<Rect>,
    /// The same for `TRACK`, if tracks can be led round what stands there, as the chip has few pins.
    past: Option<Vec<Rect>>,
}

impl WayOut {
    fn lane(&self, at: Spot) -> Rect {
        lane_at(&self.lanes, at)
    }
}

fn lane_at(lanes: &[Rect], at: Spot) -> Rect {
    moved(&lanes[usize::from(at.turn) % lanes.len()], at.at)
}

#[derive(Default)]
pub(crate) struct WaysOut {
    /// By body and side.
    own: Vec<[Vec<WayOut>; 2]>,
    /// Round all of the same, for each way that the body can be turned.
    around: Vec<[Vec<Rect>; 2]>,
    /// Those that lead to the other side, by body and the side they lead to.
    through: Vec<(usize, usize, Vec<WayOut>)>,
}

impl WaysOut {
    pub fn of(board: &Board, bodies: &[Body]) -> Self {
        let mut pads = vec![0; board.nets.len()];
        for pad in board.footprints.iter().flat_map(|f| &f.pads) {
            if let Some(count) = pads.get_mut(pad.net.0 as usize) {
                *count += 1;
            }
        }
        let poured = poured(board);
        let sides = sides(board, bodies);
        let is_led_away = |net: NetId| {
            net != NetId::NONE && pads.get(net.0 as usize).is_some_and(|&n| n > 1) && !poured.contains(&net)
        };
        // A chip in a circuit has its own pins to get out of, whatever else the circuit holds.
        let of_part = |body: &Body, side: usize, part: usize, to: To| {
            let own = (0..body.pad_nets[side].len()).filter(|&pad| body.pad_parts[side][pad] == part);
            let own: Vec<usize> = own.collect();
            let around = |pads: &[Rect]| own.iter().fold(Rect::EMPTY, |all, &pad| all.union(pads[pad]));
            let all: Vec<Rect> = body.poses.iter().map(|pose| around(&pose.pads[side])).collect();
            let is_led = |net: NetId| match to {
                To::ThisSide => is_led_away(net),
                To::OtherSide => poured.contains(&net) || is_led_away(net) && is_only_there(&sides, net, side),
            };
            let led: Vec<usize> = own
                .iter()
                .copied()
                .filter(|&pad| is_led(body.pad_nets[side][pad]))
                .collect();
            let is_of_few = led.len() < if to == To::ThisSide { MANY } else { MANY_THROUGH };
            if is_of_few && (to == To::OtherSide || own.len() < PINS_OF_A_CHIP) {
                return Vec::new();
            }
            let ways = led.iter().filter_map(|&pad| {
                let lanes = |depth: Nm| {
                    let poses = body.poses.iter().zip(&all);
                    let lanes = poses.map(|(pose, all)| lane(&pose.pads[side][pad], all, to, depth));
                    lanes.collect::<Option<Vec<_>>>()
                };
                Some(WayOut {
                    net: body.pad_nets[side][pad],
                    lanes: lanes(DEPTH)?,
                    past: if is_of_few { lanes(TRACK) } else { None },
                })
            });
            ways.collect::<Vec<_>>()
        };
        let ways = |body: &Body, side: usize, to: To| -> Vec<WayOut> {
            (0..body.parts.len())
                .flat_map(|part| of_part(body, side, part, to))
                .collect()
        };
        let own = |body: &Body| [0, 1].map(|side| ways(body, side, To::ThisSide));
        let through = bodies.iter().enumerate().flat_map(|(n, body)| {
            let to_other = |side: usize| (n, 1 - side, ways(body, side, To::OtherSide));
            [0, 1].map(to_other)
        });
        let own: Vec<[Vec<WayOut>; 2]> = bodies.iter().map(own).collect();
        let around = |(ways, body): (&[Vec<WayOut>; 2], &Body)| {
            let all =
                |ways: &Vec<WayOut>, pose: usize| ways.iter().fold(Rect::EMPTY, |all, way| all.union(way.lanes[pose]));
            [0, 1].map(|side| (0..body.poses.len()).map(|pose| all(&ways[side], pose)).collect())
        };
        Self {
            around: own.iter().zip(bodies).map(around).collect(),
            own,
            through: through.filter(|(_, _, ways)| !ways.is_empty()).collect(),
        }
    }

    /// The bodies whose pins lead to the other side, and that side.
    pub fn through(&self) -> impl Iterator<Item = (usize, usize)> {
        self.through.iter().map(|(body, side, _)| (*body, *side))
    }

    /// The same as `blocked`, for the pins of a body that lead to the side. Only a part with two pads shares the via of a
    /// pin, such as a capacitor behind a chip. A larger one covers it with the rest of its pins.
    pub fn blocked_through(&self, (chip, at): (usize, Spot), part: (&Body, Spot), side: usize) -> Nm {
        let ways = self.through.iter().find(|(body, to, _)| (*body, *to) == (chip, side));
        let shares = |way: &WayOut| part.0.pins.len() <= 2 && has(part.0, way.net);
        ways.map_or(0, |(_, _, ways)| covered(ways, at, part, side, shares))
    }

    /// How far a part stands in the ways out of the pins of a chip that it doesn't serve, or with its wrong end in that
    /// of one that it does, all added up.
    pub fn blocked(&self, (chip, at): (usize, Spot), part: (&Body, Spot), side: usize) -> Nm {
        let ways = &self.own[chip][side];
        // This is asked for all pairs that are near each other, and most have nothing in each other's way.
        let pose = &part.0.poses[usize::from(part.1.turn) % part.0.poses.len()];
        if ways.is_empty()
            || !overlap(
                &lane_at(&self.around[chip][side], at),
                &moved(&pose.whole[side], part.1.at),
            )
        {
            debug_assert_eq!(covered(ways, at, part, side, |_| false), 0);
            debug_assert!(ways.iter().all(|way| wrong_end(way, at, part, side) == 0));
            return 0;
        }
        let turned = ways.iter().filter(|way| has(part.0, way.net));
        let turned: Nm = turned.map(|way| wrong_end(way, at, part, side)).sum();
        WRONG_END * turned + covered(ways, at, part, side, |way| has(part.0, way.net))
    }
}

/// Which side the pins lead to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    ThisSide,
    OtherSide,
}

fn has(part: &Body, net: NetId) -> bool {
    part.pins.iter().any(|pin| pin.net == net)
}

/// How far a part stands in ways out, without those that it may be in.
fn covered(
    ways: &[WayOut],
    at: Spot,
    (part, spot): (&Body, Spot),
    side: usize,
    may_be: impl Fn(&WayOut) -> bool,
) -> Nm {
    if ways.is_empty() {
        return 0;
    }
    let pose = &part.poses[usize::from(spot.turn) % part.poses.len()];
    let most = |lane: Rect, of: &[Rect]| of.iter().map(|r| into(&lane, &moved(r, spot.at))).max().unwrap_or(0);
    let into = |way: &WayOut| match &way.past {
        // Any less than room for the track is none.
        Some(past) if most(lane_at(past, at), &pose.pads[side]) > 0 => DEPTH,
        Some(_) => 0,
        None => most(way.lane(at), &pose.boxes[side]),
    };
    ways.iter().filter(|way| !may_be(way)).map(into).sum()
}

/// How far a part that serves a pin has pads of other nets in the way out of it, nearer than its own pad.
fn wrong_end(way: &WayOut, at: Spot, (part, spot): (&Body, Spot), side: usize) -> Nm {
    let lane = way.lane(at);
    let pads = &part.poses[usize::from(spot.turn) % part.poses.len()].pads[side];
    let pads = pads.iter().map(|pad| into(&lane, &moved(pad, spot.at)));
    let of = |is_own: bool| {
        let pads = pads.clone().zip(&part.pad_nets[side]);
        let pads = pads.filter(|(_, net)| (**net == way.net) == is_own);
        pads.map(|(into, _)| into).max().unwrap_or(0)
    };
    let (own, other) = (of(true), of(false));
    if other > own { other } else { 0 }
}

/// By net, on how many bodies it has a pad on each side.
fn sides(board: &Board, bodies: &[Body]) -> Vec<[u32; 2]> {
    let mut sides = vec![[0; 2]; board.nets.len()];
    for body in bodies {
        for (side, nets) in body.pad_nets.iter().enumerate() {
            let nets: HashSet<NetId> = nets.iter().copied().collect();
            for net in nets {
                if let Some(count) = sides.get_mut(net.0 as usize) {
                    count[side] += 1;
                }
            }
        }
    }
    sides
}

/// Whether a net has pads of one body only on this side, and all the others on the other.
fn is_only_there(sides: &[[u32; 2]], net: NetId, side: usize) -> bool {
    let Some(count) = sides.get(net.0 as usize) else {
        return false;
    };
    count[side] == 1 && count[1 - side] > 0
}

/// Where the tracks of the pins of a part are once they are out of it. Which way a chip is turned counts by that: a pin
/// that faces away from what it leads to is led round the chip, though both are as far from each other.
pub(super) fn ends(f: &Footprint, pins: &[Point]) -> Vec<Point> {
    if pins.len() < PINS_OF_A_CHIP || is_connector(f) {
        return pins.to_vec();
    }
    let all = Rect::around(pins.iter().copied());
    let far = |from: Nm, (a, b): (Nm, Nm)| if (a - from).abs() > (b - from).abs() { a } else { b };
    let end = |&pin: &Point| {
        let lane = lane(&Rect::around([pin]), &all, To::ThisSide, DEPTH)?;
        // It is as wide as the pin, which is a point here.
        Some(Point::new(
            far(pin.x, (lane.min.x, lane.max.x)),
            far(pin.y, (lane.min.y, lane.max.y)),
        ))
    };
    pins.iter().map(|pin| end(pin).unwrap_or(*pin)).collect()
}

/// How much of the length of a lane a box covers.
fn into(lane: &Rect, r: &Rect) -> Nm {
    if !overlap(lane, r) {
        return 0;
    }
    let across = lane.max.x.min(r.max.x) - lane.min.x.max(r.min.x);
    let down = lane.max.y.min(r.max.y) - lane.min.y.max(r.min.y);
    if lane.max.x - lane.min.x > lane.max.y - lane.min.y {
        across
    } else {
        down
    }
}

/// From a pad at the side of a chip straight out, where `all` is round all its pads. `None` for one further in. To the
/// other side it is the pad with as much on both ends of it.
fn lane(r: &Rect, all: &Rect, to: To, depth: Nm) -> Option<Rect> {
    let rect = |min: (Nm, Nm), max: (Nm, Nm)| Rect {
        min: Point::new(min.0, min.1),
        max: Point::new(max.0, max.1),
    };
    let (min, max) = (all.min, all.max);
    let ways = [
        (r.min.x - min.x, rect((min.x - depth, r.min.y), (min.x, r.max.y))),
        (max.x - r.max.x, rect((max.x, r.min.y), (max.x + depth, r.max.y))),
        (r.min.y - min.y, rect((r.min.x, min.y - depth), (r.max.x, min.y))),
        (max.y - r.max.y, rect((r.min.x, max.y), (r.max.x, max.y + depth))),
    ];
    let (n, (off, out)) = ways.into_iter().enumerate().min_by_key(|(_, (off, _))| *off)?;
    let is_level = n < 2;
    let whole = match (to, is_level) {
        (To::ThisSide, _) => out,
        (To::OtherSide, true) => rect((r.min.x - depth, r.min.y), (r.max.x + depth, r.max.y)),
        (To::OtherSide, false) => rect((r.min.x, r.min.y - depth), (r.max.x, r.max.y + depth)),
    };
    (off <= ALONG).then_some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: Nm = 1_000_000;

    fn square(x: Nm, y: Nm, half: Nm) -> Rect {
        Rect::around([Point::new(x - half, y - half), Point::new(x + half, y + half)])
    }

    #[test]
    fn tracks_leave_a_chip_on_the_side_of_their_pin() {
        let row = |y: f64| (0..4).map(move |n| Point::mm(f64::from(n), y));
        let pins: Vec<Point> = row(0.0).chain(row(5.0)).chain([Point::mm(1.5, 2.5)]).collect();
        let found = ends(&Footprint::default(), &pins);
        assert_eq!((found[1], found[5]), (Point::mm(1.0, -1.5), Point::mm(1.0, 6.5)));
        assert_eq!(found[8], pins[8], "the pad in the middle has none");
        assert_eq!(ends(&Footprint::default(), &pins[..4]), pins[..4]);
    }

    #[test]
    fn a_way_out_leads_from_the_nearest_side_and_not_from_the_middle() {
        let end = 6 * MM - MM / 10;
        let pads = [(-end, 0), (end, 0), (0, -end), (0, end), (0, 0)].map(|(x, y)| square(x, y, MM / 10));
        let all = square(0, 0, 6 * MM);
        let left = lane(&pads[0], &all, To::ThisSide, DEPTH).unwrap();
        assert_eq!((left.min.x, left.max.x), (-6 * MM - DEPTH, -6 * MM));
        assert_eq!((left.min.y, left.max.y), (-MM / 10, MM / 10));
        assert_eq!(lane(&pads[4], &all, To::ThisSide, DEPTH), None);
        // Seen from the other side it goes over the pad, which reaches from 5.8 to 6 mm.
        let over = lane(&pads[1], &all, To::OtherSide, DEPTH).unwrap();
        assert_eq!((over.min.x, over.max.x), (6 * MM - MM / 5 - DEPTH, 6 * MM + DEPTH));
        // It reaches from 7 to 9 mm, and the lane to 7.5 mm.
        assert_eq!(into(&left, &square(-8 * MM, 0, MM)), MM / 2);
        assert_eq!(into(&left, &square(-8 * MM, 3 * MM, MM)), 0);
    }
}

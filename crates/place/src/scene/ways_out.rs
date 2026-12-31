//! The ways out of the pins of a chip, which only a part that serves the pin may stand in.
//!
//! A row of capacitors and resistors round a chip shuts its signals in: each then needs a via between its pad and the
//! part in front of it. Hand-made boards have the capacitors at the supply pins, and nothing in front of the others.

use ecad_model::*;

use super::wires::poured;
use super::{Body, Spot, moved, overlap};

/// Fewer pins than this can be led round what stands in front of them.
const MANY: usize = 16;
/// How far from the ends of its pins a chip has to be free. A via with its gaps takes up to a millimetre, and a track passes it.
pub(crate) const DEPTH: Nm = 1_500_000;
/// Pads this close to the side of a chip are along it. Those further in are led out between the others.
const ALONG: Nm = 300_000;

struct WayOut {
    net: NetId,
    /// Straight out from the pad for `DEPTH`, for each way that the body can be turned.
    lanes: Vec<Rect>,
}

/// By body and side.
#[derive(Default)]
pub(crate) struct WaysOut(Vec<[Vec<WayOut>; 2]>);

impl WaysOut {
    pub fn of(board: &Board, bodies: &[Body]) -> Self {
        let mut pads = vec![0; board.nets.len()];
        for pad in board.footprints.iter().flat_map(|f| &f.pads) {
            if let Some(count) = pads.get_mut(pad.net.0 as usize) {
                *count += 1;
            }
        }
        let poured = poured(board);
        let is_led_away = |net: NetId| {
            net != NetId::NONE && pads.get(net.0 as usize).is_some_and(|&n| n > 1) && !poured.contains(&net)
        };
        // A chip in a circuit has its own pins to get out of, whatever else the circuit holds.
        let of_part = |body: &Body, side: usize, part: usize| {
            let own = (0..body.pad_nets[side].len()).filter(|&pad| body.pad_parts[side][pad] == part);
            let own: Vec<usize> = own.collect();
            let around = |pads: &[Rect]| own.iter().fold(Rect::EMPTY, |all, &pad| all.union(pads[pad]));
            let all: Vec<Rect> = body.poses.iter().map(|pose| around(&pose.pads[side])).collect();
            let ways = own.iter().filter(|&&pad| is_led_away(body.pad_nets[side][pad]));
            let ways = ways.filter_map(|&pad| {
                let lanes = body
                    .poses
                    .iter()
                    .zip(&all)
                    .map(|(pose, all)| lane(&pose.pads[side][pad], all));
                Some(WayOut {
                    net: body.pad_nets[side][pad],
                    lanes: lanes.collect::<Option<_>>()?,
                })
            });
            let ways: Vec<WayOut> = ways.collect();
            if ways.len() < MANY { Vec::new() } else { ways }
        };
        let ways = |body: &Body, side: usize| {
            (0..body.parts.len())
                .flat_map(|part| of_part(body, side, part))
                .collect()
        };
        Self(bodies.iter().map(|body| [ways(body, 0), ways(body, 1)]).collect())
    }

    /// How far a part stands in the ways out of the pins of a chip that it doesn't serve, all added up.
    pub fn blocked(&self, (chip, at): (usize, Spot), (part, spot): (&Body, Spot), side: usize) -> Nm {
        let ways = &self.0[chip][side];
        if ways.is_empty() {
            return 0;
        }
        let boxes = &part.poses[usize::from(spot.turn) % part.poses.len()].boxes[side];
        let into = |way: &WayOut| {
            let lane = moved(&way.lanes[usize::from(at.turn) % way.lanes.len()], at.at);
            let into = boxes.iter().map(|r| into(&lane, &moved(r, spot.at)));
            into.max().unwrap_or(0)
        };
        let serves = |way: &&WayOut| part.pins.iter().any(|pin| pin.net == way.net);
        ways.iter().filter(|way| !serves(way)).map(into).sum()
    }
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

/// From a pad at the side of a chip straight out, where `all` is round all its pads. `None` for one further in.
fn lane(r: &Rect, all: &Rect) -> Option<Rect> {
    let rect = |min: (Nm, Nm), max: (Nm, Nm)| Rect {
        min: Point::new(min.0, min.1),
        max: Point::new(max.0, max.1),
    };
    let (min, max) = (all.min, all.max);
    let ways = [
        (r.min.x - min.x, rect((min.x - DEPTH, r.min.y), (min.x, r.max.y))),
        (max.x - r.max.x, rect((max.x, r.min.y), (max.x + DEPTH, r.max.y))),
        (r.min.y - min.y, rect((r.min.x, min.y - DEPTH), (r.max.x, min.y))),
        (max.y - r.max.y, rect((r.min.x, max.y), (r.max.x, max.y + DEPTH))),
    ];
    let nearest = ways.into_iter().min_by_key(|(off, _)| *off)?;
    (nearest.0 <= ALONG).then_some(nearest.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: Nm = 1_000_000;

    fn square(x: Nm, y: Nm, half: Nm) -> Rect {
        Rect::around([Point::new(x - half, y - half), Point::new(x + half, y + half)])
    }

    #[test]
    fn a_way_out_leads_from_the_nearest_side_and_not_from_the_middle() {
        let end = 6 * MM - MM / 10;
        let pads = [(-end, 0), (end, 0), (0, -end), (0, end), (0, 0)].map(|(x, y)| square(x, y, MM / 10));
        let all = square(0, 0, 6 * MM);
        let left = lane(&pads[0], &all).unwrap();
        assert_eq!((left.min.x, left.max.x), (-6 * MM - DEPTH, -6 * MM));
        assert_eq!((left.min.y, left.max.y), (-MM / 10, MM / 10));
        assert_eq!(lane(&pads[4], &all), None);
        // It reaches from 7 to 9 mm, and the lane to 7.5 mm.
        assert_eq!(into(&left, &square(-8 * MM, 0, MM)), MM / 2);
        assert_eq!(into(&left, &square(-8 * MM, 3 * MM, MM)), 0);
    }
}

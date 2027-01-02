//! Which differential pairs need a free way over the board, and between which parts.

use ecad_model::{Board, NetId};
use ecad_place::{Need, PadRef, Wish};
use ecad_route::World;

use crate::kinds::route_nets::in_series::{Coupled, coupled};
use crate::kinds::route_nets::known_pairs::all_pairs;

/// What a millimetre of another part in the way counts. A pair that has to go under one takes four vias.
const IN_THE_WAY: f64 = 2.0;

/// A wish for each pair, between the two parts with the most pins that both halves lead to.
pub(super) fn lanes(world: &World) -> Vec<Wish> {
    let coupled = coupled(world);
    let mut seen: Vec<NetId> = Vec::new();
    let mut wishes = Vec::new();
    for pair in all_pairs(world) {
        if !seen.contains(&pair[0]) {
            let halves = whole(pair, &coupled);
            wishes.extend(lane(world.board(), &halves));
            seen.extend(halves.concat());
        }
    }
    wishes
}

/// Both halves of a pair with all of their nets, on either side of the parts in series.
fn whole(pair: [NetId; 2], coupled: &[Coupled]) -> [Vec<NetId>; 2] {
    let mut halves = pair.map(|net| vec![net]);
    let mut n = 0;
    while let Some(&net) = halves[0].get(n) {
        let on = [net, halves[1][n]];
        let is_turned = |pair: [NetId; 2]| pair[0] == on[1] && pair[1] == on[0];
        for next in coupled.iter().filter_map(|c| match () {
            () if c.before == on => Some(c.after),
            () if c.after == on => Some(c.before),
            () if is_turned(c.after) => Some([c.before[1], c.before[0]]),
            () => None,
        }) {
            if !halves.iter().flatten().any(|net| next.contains(net)) {
                halves[0].push(next[0]);
                halves[1].push(next[1]);
            }
        }
        n += 1;
    }
    halves
}

fn lane(board: &Board, halves: &[Vec<NetId>; 2]) -> Option<Wish> {
    let on = |part: usize, half: usize| {
        let mut pads = board.footprints[part].pads.iter();
        let pad = pads.position(|pad| halves[half].contains(&pad.net))? as u32;
        Some(PadRef { part: part as u32, pad })
    };
    let parts = 0..board.footprints.len();
    let mut ends: Vec<[PadRef; 2]> = parts.clone().filter_map(|n| Some([on(n, 0)?, on(n, 1)?])).collect();
    ends.sort_by_key(|pads| std::cmp::Reverse(board.footprints[pads[0].part as usize].pads.len()));
    let [from, to, ..] = ends[..] else {
        return None;
    };
    // What guards it and what it is coupled by lies on its way.
    let is_end = |part: u32| [from, to].iter().any(|pads| pads[0].part == part);
    let through = parts.filter(|&n| on(n, 0).or(on(n, 1)).is_some()).map(|n| n as u32);
    Some(Wish {
        need: Need::Lane {
            from,
            to,
            through: through.filter(|&part| !is_end(part)).collect(),
        },
        weight: IN_THE_WAY,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Footprint, Pad};

    use super::*;

    #[test]
    fn a_lane_leads_from_the_chip_to_the_connector_past_what_guards_it() {
        let part = |nets: &[u32]| {
            let pad = |net: &u32| Pad {
                net: NetId(*net),
                ..Pad::default()
            };
            Arc::new(Footprint {
                pads: nets.iter().map(pad).collect(),
                ..Footprint::default()
            })
        };
        let board = Board {
            footprints: Arc::new(vec![
                part(&[1, 2, 3]),
                part(&[1, 0]),
                part(&[3, 4, 5, 1, 2, 6]),
                part(&[1, 2, 4, 5]),
            ]),
            ..Board::default()
        };
        let at = |part, pads: [u32; 2]| pads.map(|pad| PadRef { part, pad });
        let need = lane(&board, &[vec![NetId(1)], vec![NetId(2)]]).map(|wish| wish.need);
        assert_eq!(
            need,
            Some(Need::Lane {
                from: at(2, [3, 4]),
                to: at(3, [0, 1]),
                through: vec![0, 1],
            })
        );
        assert!(
            lane(&board, &[vec![NetId(3)], vec![NetId(6)]]).is_none(),
            "both halves lead to one part only"
        );
    }

    #[test]
    fn a_pair_goes_on_behind_its_capacitors_and_those_after_them() {
        let coupled = |before: [u32; 2], after: [u32; 2]| Coupled {
            parts: [0, 1],
            before: before.map(NetId),
            after: after.map(NetId),
        };
        // The second one swaps the halves.
        let all = [
            coupled([1, 2], [3, 4]),
            coupled([5, 6], [4, 3]),
            coupled([7, 8], [9, 10]),
        ];
        let halves = whole([1, 2].map(NetId), &all);
        assert_eq!(halves, [[1, 3, 6], [2, 4, 5]].map(|half| half.map(NetId).to_vec()));
    }
}

//! Which differential pairs need a free way over the board, and between which parts.

use ecad_model::{Board, NetId};
use ecad_place::{Need, PadRef, Wish};
use ecad_route::World;

use crate::kinds::route_nets::known_pairs::all_pairs;

/// What a millimetre of another part in the way counts. A pair that has to go under one takes four vias.
const IN_THE_WAY: f64 = 2.0;

/// A wish for each pair, between the two parts with the most pins that both halves lead to.
pub(super) fn lanes(world: &World) -> Vec<Wish> {
    let lane = |nets| lane(world.board(), nets);
    all_pairs(world).into_iter().filter_map(lane).collect()
}

fn lane(board: &Board, nets: [NetId; 2]) -> Option<Wish> {
    let ends = (0..).zip(board.footprints.iter()).filter_map(|(part, f)| {
        let pad = |net| f.pads.iter().position(|pad| pad.net == net);
        let pads = [pad(nets[0])?, pad(nets[1])?].map(|pad| PadRef { part, pad: pad as u32 });
        Some((f.pads.len(), pads))
    });
    let mut ends: Vec<(usize, [PadRef; 2])> = ends.collect();
    ends.sort_by_key(|(pins, _)| std::cmp::Reverse(*pins));
    let [(_, from), (_, to), ..] = ends[..] else {
        return None;
    };
    Some(Wish {
        need: Need::Lane { from, to },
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
        let need = lane(&board, [NetId(1), NetId(2)]).map(|wish| wish.need);
        assert_eq!(
            need,
            Some(Need::Lane {
                from: at(2, [3, 4]),
                to: at(3, [0, 1])
            })
        );
        assert!(
            lane(&board, [NetId(3), NetId(6)]).is_none(),
            "both halves lead to one part only"
        );
    }
}

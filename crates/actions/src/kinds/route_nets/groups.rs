//! Signals that lead from one part to another together, such as the lines of a memory card or of a header. A person plans
//! them as one bundle before any track is drawn.

use std::collections::BTreeMap;

use ecad_model::{Board, NetId, Point};

use super::{matching::all_signals, wide_supplies::carrying};
use crate::Run;

/// Fewer nets than this are no bundle.
const LEAST: usize = 3;
/// A part with fewer pads than this is on the way of a signal and not an end of it.
const LEAST_PADS: usize = 5;

/// The two parts that a net leads to, and which of them it touches itself.
type Leads = ([usize; 2], [bool; 2]);

/// The nets of each bundle in the order of their pads round the larger part. What goes on behind a row of resistors is a
/// bundle of its own.
pub(super) fn groups(run: &Run) -> Vec<Vec<NetId>> {
    bundles(run.world.board(), &carrying(run))
}

fn bundles(board: &Board, supplies: &[NetId]) -> Vec<Vec<NetId>> {
    let mut all: BTreeMap<Leads, Vec<(f64, NetId)>> = BTreeMap::new();
    for nets in all_signals(board) {
        let Some(ends) = ends(board, &nets) else { continue };
        for net in nets.into_iter().filter(|net| !supplies.contains(net)) {
            let on = ends.map(|part| pad_of(board, part, net));
            if let Some(turn) = on
                .into_iter()
                .zip(ends)
                .find_map(|(at, part)| Some(turn(board, part, at?)))
            {
                all.entry((ends, on.map(|at| at.is_some())))
                    .or_default()
                    .push((turn, net));
            }
        }
    }
    let bundles = all.into_values().filter(|nets| nets.len() >= LEAST);
    let in_order = |mut nets: Vec<(f64, NetId)>| {
        nets.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        nets.into_iter().map(|(_, net)| net).collect()
    };
    bundles.map(in_order).collect()
}

/// The two parts with the most pads on a signal, the largest first. `None` where it doesn't lead from one to another, or
/// to more than two.
fn ends(board: &Board, nets: &[NetId]) -> Option<[usize; 2]> {
    let is_end = |&part: &usize| {
        let pads = &board.footprints[part].pads;
        pads.len() >= LEAST_PADS && pads.iter().any(|pad| nets.contains(&pad.net))
    };
    let mut ends: Vec<usize> = (0..board.footprints.len()).filter(is_end).collect();
    ends.sort_by_key(|&part| std::cmp::Reverse(board.footprints[part].pads.len()));
    <[usize; 2]>::try_from(ends).ok()
}

/// Where the first pad of a part on a net is.
fn pad_of(board: &Board, part: usize, net: NetId) -> Option<Point> {
    let part = &board.footprints[part];
    let pad = part.pads.iter().find(|pad| pad.net == net)?;
    Some(part.place.apply(pad.at))
}

/// The direction of a place from the middle of a part.
fn turn(board: &Board, part: usize, at: Point) -> f64 {
    let middle = board.footprints[part].place.at;
    ((at.y - middle.y) as f64).atan2((at.x - middle.x) as f64)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Footprint, Net, Pad, Placement, mm};

    use super::*;

    /// A part with a pad for each net, one below the other.
    fn part(x: f64, nets: &[u32]) -> Arc<Footprint> {
        let pad = |(n, net): (usize, &u32)| Pad {
            net: NetId(*net),
            at: Point::new(mm(1.0), mm(n as f64)),
            ..Pad::default()
        };
        Arc::new(Footprint {
            place: Placement {
                at: Point::new(mm(x), 0),
                ..Placement::default()
            },
            pads: nets.iter().enumerate().map(pad).collect(),
            ..Footprint::default()
        })
    }

    #[test]
    fn nets_between_the_same_two_parts_are_a_bundle_in_the_order_of_the_pads() {
        let board = Board {
            nets: Arc::new(vec![Net::default(); 9]),
            footprints: Arc::new(vec![
                part(0.0, &[3, 1, 5, 2, 4, 7, 8]),
                part(20.0, &[1, 2, 3, 4, 6]),
                part(10.0, &[1, 0]),
                part(30.0, &[7, 8, 6, 0, 0]),
            ]),
            ..Board::default()
        };
        let nets = |nets: &[u32]| nets.iter().map(|&net| NetId(net)).collect::<Vec<_>>();
        assert_eq!(
            bundles(&board, &[NetId(4)]),
            [nets(&[3, 1, 2])],
            "4 is a supply, and 7 and 8 are too few"
        );
        assert_eq!(bundles(&board, &[]), [nets(&[3, 1, 2, 4])]);
    }
}

//! Lengths of nets, and of the way between two items.

mod common;

use std::sync::Arc;

use common::sketch::*;
use ecad_connect::{Connectivity, ItemId, Length};
use ecad_model::*;

const FIRST: ItemId = ItemId::Pad { footprint: 0, pad: 0 };
const SECOND: ItemId = ItemId::Pad { footprint: 0, pad: 1 };

/// Two pads 20 mm apart, on a board with this copper between them.
fn joined_by(tracks: Vec<Track>, vias: Vec<Via>) -> Connectivity {
    let mut board = board(3, 1);
    board.thickness = mm(1.6);
    board.footprints = Arc::new(vec![Arc::new(part(
        (0.0, 0.0),
        vec![pad(1, (0.0, 0.0)), pad(1, (20.0, 0.0))],
    ))]);
    (board.tracks, board.vias) = (Arc::new(tracks), Arc::new(vias));
    Connectivity::new(&board)
}

#[test]
fn the_way_is_the_shortest_and_leaves_out_stubs() {
    let state = joined_by(
        vec![
            track(1, 0, (0.0, 0.0), (0.0, 5.0)),
            track(1, 0, (0.0, 5.0), (20.0, 5.0)),
            // Goes 3 mm past the track that it joins.
            track(1, 0, (20.0, 0.0), (20.0, 8.0)),
            // A longer way round.
            track(1, 0, (0.0, 5.0), (0.0, 9.0)),
            track(1, 0, (0.0, 9.0), (20.0, 9.0)),
            track(1, 0, (20.0, 8.0), (20.0, 9.0)),
        ],
        vec![],
    );
    let way = state.length_between(FIRST, SECOND).unwrap();
    assert_eq!((way.tracks, way.vias, way.via_count), (mm(30.0), 0, 0));
    assert_eq!(state.length_of(NetId(1)).tracks, mm(58.0));
}

#[test]
fn vias_count_between_the_layers_in_use() {
    let state = joined_by(
        vec![
            track(1, 0, (0.0, 0.0), (5.0, 0.0)),
            track(1, 1, (5.0, 0.0), (15.0, 0.0)),
            track(1, 0, (15.0, 0.0), (20.0, 0.0)),
        ],
        vec![via(1, (0, 2), (5.0, 0.0)), via(1, (0, 2), (15.0, 0.0))],
    );
    // Without a stack, three layers are half the thickness apart.
    let expected = Length {
        tracks: mm(20.0),
        vias: mm(1.6),
        via_count: 2,
    };
    assert_eq!(state.length_between(FIRST, SECOND), Some(expected));
    assert_eq!(state.length_of(NetId(1)), expected);

    // The first via leads nowhere without the track below, and the second one goes down to it.
    let [first, second] = [0, 1].map(ItemId::Via);
    let some = |items: &[ItemId]| state.length_of_items(items.iter().copied());
    assert_eq!(some(&[ItemId::Track(0), first]).total(), mm(5.0));
    let down = some(&[ItemId::Track(1), second, ItemId::Track(2)]);
    assert_eq!((down.tracks, down.vias, down.via_count), (mm(15.0), mm(0.8), 1));
}

#[test]
fn arcs_count_along_the_curve() {
    let half_circle = Track {
        shape: TrackShape::Arc(Arc3 {
            start: at((0.0, 0.0)),
            mid: at((10.0, -10.0)),
            end: at((20.0, 0.0)),
        }),
        ..track(1, 0, (0.0, 0.0), (0.0, 0.0))
    };
    let state = joined_by(vec![half_circle], vec![]);
    let way = state.length_between(FIRST, SECOND).unwrap().tracks;
    // Under a pad the way is straight, which makes up a little less than the curve.
    let curve = mm(10.0 * std::f64::consts::PI);
    assert!((curve - 500..=curve).contains(&way), "{way}");
}

#[test]
fn there_is_no_way_across_a_gap_or_through_a_zone() {
    let half = || track(1, 0, (0.0, 0.0), (9.0, 0.0));
    assert_eq!(joined_by(vec![half()], vec![]).length_between(FIRST, SECOND), None);

    let mut board = board(1, 2);
    board.footprints = Arc::new(vec![Arc::new(part(
        (0.0, 0.0),
        vec![pad(1, (0.0, 0.0)), pad(1, (20.0, 0.0))],
    ))]);
    board.zones = Arc::new(vec![Arc::new(zone(1, 0, &[((-1.0, -1.0), (21.0, 1.0))]))]);
    let state = Connectivity::new(&board);
    assert_eq!((state.missing(), state.length_between(FIRST, SECOND)), (0, None));
}

/// KiCad has a board for this, with rules that say how long each net is.
#[test]
#[ignore = "needs the corpus"]
fn agrees_with_kicad() {
    let board = common::load("qa/data/pcbnew/length_calculations.kicad_pcb").board;
    let state = Connectivity::new(&board);
    // Case 5 turns within a pad. The rules allow 1 um there, for corners that KiCad cuts straight.
    for (case, length) in [13.335, 28.475, 28.475, 43.615, 13.5475, 13.335, 33.51, 28.475]
        .into_iter()
        .enumerate()
    {
        let class = format!("CASE_{}", case + 1);
        let is_it = |net: &Net| *board.classes[net.class as usize].name == *class;
        let net = NetId(board.nets.iter().position(is_it).unwrap() as u32);
        let pads = state
            .clusters(net)
            .flatten()
            .filter(|item| matches!(item, ItemId::Pad { .. }));
        let [a, b] = pads.collect::<Vec<_>>()[..] else {
            panic!("{class}")
        };
        for found in [state.length_of(net), state.length_between(a, b).unwrap()] {
            assert!((found.total() - mm(length)).abs() <= 1500, "{class}: {found:?}");
        }
    }
}

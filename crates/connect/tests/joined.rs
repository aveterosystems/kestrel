//! What joins what, which net it counts as, and what is left to connect.

mod common;

use std::sync::Arc;

use common::sketch::*;
use ecad_connect::{Connectivity, ItemId};
use ecad_model::*;

fn look(
    board: &mut Board,
    tracks: Vec<Track>,
    vias: Vec<Via>,
    parts: Vec<Footprint>,
    zones: Vec<Zone>,
) -> Connectivity {
    board.tracks = Arc::new(tracks);
    board.vias = Arc::new(vias);
    board.footprints = Arc::new(parts.into_iter().map(Arc::new).collect());
    board.zones = Arc::new(zones.into_iter().map(Arc::new).collect());
    Connectivity::new(board)
}

fn net_of(state: &Connectivity, item: ItemId) -> u32 {
    state.net_of(item).unwrap().0
}

fn pad_id(footprint: usize, pad: usize) -> ItemId {
    ItemId::Pad { footprint, pad }
}

#[test]
fn tracks_take_the_net_of_the_pad_they_lead_to() {
    let tracks = || vec![track(2, 0, (0.0, 0.0), (5.0, 0.0)), track(0, 0, (5.0, 0.0), (9.0, 0.0))];
    let state = look(
        &mut board(1, 3),
        tracks(),
        vec![],
        vec![part((0.0, 0.0), vec![pad(1, (0.0, 0.0))])],
        vec![],
    );
    assert_eq!([0, 1].map(|i| net_of(&state, ItemId::Track(i))), [1, 1]);
    assert!(state.shorts().is_empty());

    // Two pads that disagree leave everything as it was, and that is a short.
    let ends = || part((0.0, 0.0), vec![pad(1, (0.0, 0.0)), pad(3, (9.0, 0.0))]);
    let state = look(&mut board(1, 3), tracks(), vec![], vec![ends()], vec![]);
    assert_eq!([0, 1].map(|i| net_of(&state, ItemId::Track(i))), [2, 0]);
    assert_eq!(state.shorts().len(), 3);

    // Zones pass no net on, except to a via that touches nothing else.
    let plane = || zone(3, 0, &[((-1.0, -1.0), (10.0, 1.0))]);
    let state = look(
        &mut board(1, 3),
        tracks(),
        vec![via(0, (0, 0), (9.0, 0.6))],
        vec![],
        vec![plane()],
    );
    assert_eq!([0, 1].map(|i| net_of(&state, ItemId::Track(i))), [2, 2]);
    assert_eq!(net_of(&state, ItemId::Via(0)), 3);
}

#[test]
fn holes_join_the_layers_they_run_through() {
    let tracks = || {
        (0..4)
            .map(|layer| track(1, layer, (0.0, 0.0), (5.0, 0.0)))
            .collect::<Vec<_>>()
    };
    let pieces = |vias, parts| {
        look(&mut board(4, 1), tracks(), vias, parts, vec![])
            .clusters(NetId(1))
            .count()
    };
    assert_eq!(pieces(vec![], vec![]), 4);
    assert_eq!(pieces(vec![via(1, (0, 3), (0.0, 0.0))], vec![]), 1);
    assert_eq!(pieces(vec![via(1, (1, 2), (0.0, 0.0))], vec![]), 3);
    // The wall of the hole joins where there is no ring, but reaches less far.
    let bare = |x| Via {
        pads: on(&[0, 3]),
        ..via(1, (0, 3), (x, 0.0))
    };
    assert_eq!(pieces(vec![bare(-0.2)], vec![]), 1);
    assert_eq!(pieces(vec![bare(-0.3)], vec![]), 3);

    let hole = |kind| Pad {
        kind,
        drill: Some((mm(0.5), mm(0.5))),
        layers: on(&[0, 3]),
        ..pad(1, (0.0, 0.0))
    };
    assert_eq!(pieces(vec![], vec![part((0.0, 0.0), vec![hole(PadKind::Through)])]), 1);
    assert_eq!(pieces(vec![], vec![part((0.0, 0.0), vec![hole(PadKind::Unplated)])]), 4);
}

#[test]
fn shorts_leave_out_what_is_meant_to_touch() {
    let crossing = vec![
        track(1, 0, (0.0, 0.0), (4.0, 0.0)),
        track(2, 0, (2.0, 2.0), (2.0, -2.0)),
        track(3, 1, (1.0, 2.0), (1.0, -2.0)),
    ];
    let pads = || vec![pad(1, (0.0, 0.0)), pad(2, (2.0, 2.0))];
    let state = look(
        &mut board(2, 3),
        crossing,
        vec![],
        vec![part((0.0, 0.0), pads())],
        vec![],
    );
    let [short] = state.shorts()[..] else {
        panic!("{:?}", state.shorts())
    };
    assert_eq!(short.items, [ItemId::Track(0), ItemId::Track(1)]);
    assert_eq!((short.nets, short.layer), ([NetId(1), NetId(2)], LayerId(0)));

    // Two pads that overlap, with a line drawn across both.
    let shorts = |ties: Vec<Vec<Arc<str>>>| {
        let mut tie = part((0.0, 0.0), vec![pad(1, (0.0, 0.0)), pad(2, (0.8, 0.0))]);
        tie.pads[1].number = "2".into();
        tie.shapes = vec![line(0, 0, (-1.0, 0.0), (2.0, 0.0))];
        tie.net_ties = ties;
        // Reaches its own pad, and the line past it.
        let lead = vec![track(1, 0, (-5.0, 0.0), (-0.3, 0.0))];
        look(&mut board(1, 2), lead, vec![], vec![tie], vec![]).shorts().len()
    };
    assert_eq!(shorts(vec![]), 4);
    assert_eq!(shorts(vec![vec!["1".into(), "2".into()]]), 0);
}

#[test]
fn ends_that_meet_nothing_are_loose() {
    let tracks = vec![
        track(1, 0, (0.0, 0.0), (5.0, 0.0)),
        track(1, 0, (5.0, 0.0), (5.0, 5.0)),
        track(1, 1, (0.0, 0.0), (3.0, 0.0)),
    ];
    let vias = vec![via(1, (0, 1), (0.0, 0.0)), via(1, (0, 1), (5.0, 2.0))];
    let state = look(&mut board(2, 1), tracks, vias, vec![], vec![]);
    let loose: Vec<_> = state.loose_ends().iter().map(|end| (end.item, end.at)).collect();
    let expected = [
        (ItemId::Track(1), at((5.0, 5.0))),
        (ItemId::Track(2), at((3.0, 0.0))),
        (ItemId::Via(1), at((5.0, 2.0))),
    ];
    assert_eq!(loose, expected);
}

#[test]
fn lines_run_between_the_nearest_anchors() {
    let pads = |xs: &[f64]| part((0.0, 0.0), xs.iter().map(|&x| pad(1, (x, 0.0))).collect());
    let tracks = vec![track(1, 0, (0.0, 0.0), (6.0, 0.0))];
    let state = look(&mut board(1, 1), tracks, vec![], vec![pads(&[0.0, 10.0, 25.0])], vec![]);
    let lines: Vec<_> = state
        .lines()
        .map(|line| [line.from.at.x, line.to.at.x].map(to_mm))
        .collect();
    assert_eq!((state.missing(), state.missing_on(NetId(1))), (2, 2));
    assert_eq!(lines, [[6.0, 10.0], [10.0, 25.0]]);

    // To a zone, a line ends on its edge. Zones that nothing leads to ask for no line.
    let zones = vec![
        zone(1, 0, &[((-2.0, -2.0), (6.0, 2.0))]),
        zone(1, 0, &[((40.0, 0.0), (50.0, 5.0))]),
    ];
    let state = look(&mut board(1, 1), vec![], vec![], vec![pads(&[0.0, 10.0])], zones);
    let [line] = state.lines().collect::<Vec<_>>()[..] else {
        panic!("{:?}", state.lines().collect::<Vec<_>>())
    };
    let mut ends = [line.from, line.to];
    ends.sort_by_key(|end| end.at.x);
    assert_eq!(ends.map(|end| end.at), [at((6.0, 0.0)), at((10.0, 0.0))]);
    assert_eq!(
        ends.map(|end| end.item),
        [ItemId::Fill { zone: 0, fill: 0 }, pad_id(0, 1)]
    );
    assert_eq!(
        state.cluster_of(pad_id(0, 0)),
        [pad_id(0, 0), ItemId::Fill { zone: 0, fill: 0 }]
    );
}

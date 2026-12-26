//! What a net asks for itself, on the way: width and via, layers, loops, and which pad comes next.

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::sketch::{At, at, pad, track};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::History;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::{NetRange, NetRules};

fn through_hole(net: u32, place: At) -> Pad {
    Pad {
        kind: PadKind::Through,
        layers: sketch::on(&[0, 1, 2, 3]),
        ..pad(net, place)
    }
}

/// The board with settings of net 1, as the panel makes them.
fn asking(mut board: Board, change: impl FnOnce(&mut NetRules)) -> Board {
    let mut settings = NetRules::default();
    change(&mut settings);
    let done = world(&board).rules().change_nets(&[(NetId(1), settings)]).unwrap();
    (board.custom_rules, board.net_routing) = (done.custom_rules, done.net_routing);
    board
}

fn usual(figure: f64) -> NetRange {
    NetRange {
        usual: Some(mm(figure)),
        ..NetRange::default()
    }
}

#[test]
fn a_net_with_its_own_usual_width_and_via_is_routed_with_them() {
    let plain = with_pads(vec![pad(1, (0.0, 0.0)), pad(2, (0.0, 5.0))]);
    let board = asking(plain, |net| {
        (net.track_width, net.via_diameter, net.via_hole) = (usual(0.45), usual(0.9), usual(0.5));
    });
    for (from, width, size, hole) in [(0.0, 0.45, 0.9, 0.5), (5.0, 0.2, 0.6, 0.3)] {
        let mut route = start(&board, (0.0, from));
        route.move_to(at((6.0, from)));
        let preview = route.change_layer(BOTTOM, Through::All);
        assert!(preview.head.tracks.iter().all(|t| t.width == mm(width)));
        let via = &preview.head.vias[0];
        assert_eq!((via.size, via.drill), (mm(size), mm(hole)));
    }
}

#[test]
fn a_net_stays_off_the_layers_it_is_kept_from() {
    let plain = with_pads(vec![through_hole(1, (0.0, 0.0)), pad(1, (20.0, 0.0))]);
    let board = asking(plain, |net| net.layers_off = sketch::on(&[1, 3]));
    // Asked for on the bottom, it starts where it may be.
    let mut route = start_with(&board, (0.0, 0.0), Options::on(BOTTOM));
    assert_eq!(route.layer(), TOP);
    assert_eq!(route.reachable_layers(Through::All), [LayerId(2)]);
    for place in [(0.0, 0.0), (5.0, 0.0)] {
        route.move_to(at(place));
        route.change_layer(BOTTOM, Through::All);
        assert_eq!((route.layer(), route.next_layer()), (TOP, None));
    }
    // One it may be on is reached, and where faults are only marked, any is.
    route.change_layer(LayerId(2), Through::All);
    assert_eq!(route.next_layer(), Some(LayerId(2)));
    route.set_mode(Mode::Mark);
    route.change_layer(BOTTOM, Through::All);
    assert_eq!(route.next_layer(), Some(BOTTOM));
}

/// The net's old way, from pad to pad over a corner, and a new straight one.
fn routed_again(keeps_loops: bool) -> usize {
    let board = Board {
        tracks: Arc::new(vec![
            track(1, 0, (0.0, 0.0), (5.0, 5.0)),
            track(1, 0, (5.0, 5.0), (10.0, 0.0)),
        ]),
        ..with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0))])
    };
    let board = asking(board, |net| net.routing.keeps_loops = keeps_loops);
    let options = Options {
        removes_loops: true,
        ..Options::on(TOP)
    };
    let mut route = start_with(&board, (0.0, 0.0), options);
    route.move_to(at((10.0, 0.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let mut history = History::new(board);
    history.apply(&route.command().unwrap()).unwrap();
    let count = history.board().tracks.len();
    history.undo();
    assert_eq!(history.board().tracks.len(), 2);
    count
}

#[test]
fn the_old_way_goes_unless_the_net_keeps_its_loops() {
    assert_eq!(routed_again(false), 1);
    assert_eq!(routed_again(true), 3);
}

#[test]
fn a_route_finishes_at_the_pad_that_comes_next() {
    let places = [(0.0, 0.0), (6.0, 0.0), (0.0, 9.0)];
    let mut board = with_pads(places.map(|place| pad(1, place)).to_vec());
    for (n, part) in Arc::make_mut(&mut board.footprints).iter_mut().enumerate() {
        Arc::make_mut(part).uuid = n.to_string().into();
    }
    let hub = PadName {
        footprint: "2".into(),
        number: "1".into(),
    };
    let finish = |board: &Board| {
        let mut route = start(board, (0.0, 0.0));
        let connected = Connectivity::new(board);
        route.finish(&connected, &Arc::new(AtomicBool::new(false))).unwrap();
        route.preview().fixed.tracks.last().map(ends).unwrap().1
    };
    assert_eq!(finish(&board), at(places[1]));
    let star = asking(board, |net| net.routing.topology = Topology::Star(hub));
    assert_eq!(finish(&star), at(places[2]));
}

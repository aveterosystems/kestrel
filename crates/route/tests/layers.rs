//! Changing layer in the middle of a track or a pair: a via goes in at the head and the route goes on from it on the
//! new layer. Where no via can go, the route stays as it was. Taking the click back takes the via and the layer
//! change back together. It is all one route, laid as one step.

mod common;

use std::sync::Arc;

use common::sketch::{at, pad};
use common::*;
use ecad_edit::{Command, New};
use ecad_model::*;
use ecad_route::*;

const INNER: LayerId = LayerId(1);

fn vias_of(command: &Command) -> usize {
    let Command::Route { add, .. } = command else { return 0 };
    add.iter().filter(|new| matches!(new, New::Via(_))).count()
}

#[test]
fn a_track_goes_on_through_two_changes_of_layer_as_one_route() {
    let board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (20.0, 0.0))]);
    let mut route = start(&board, (0.0, 0.0));
    assert_eq!(route.reachable_layers(Through::All), [LayerId(1), LayerId(2), BOTTOM]);
    route.move_to(at((5.0, 0.0)));
    route.change_layer(INNER, Through::All);
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(route.layer(), INNER);
    route.move_to(at((10.0, 0.0)));
    route.change_layer(BOTTOM, Through::All);
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(route.layer(), BOTTOM);
    // The next leg starts at the via, at the pointer, on the new layer.
    let preview = route.move_to(at((15.0, 0.0)));
    assert_eq!(preview.head.tracks[0].layer, BOTTOM);
    assert_eq!(ends(&preview.head.tracks[0]).0, at((10.0, 0.0)));
    // Taking the last click back takes its via and its layer with it, and the track is still on its way.
    assert!(route.take_back());
    assert_eq!(route.layer(), INNER);
    assert_eq!(route.preview().fixed.vias.len(), 1);
    assert!(!route.is_done());
    route.move_to(at((10.0, 0.0)));
    route.change_layer(BOTTOM, Through::All);
    route.fix();
    route.move_to(at((17.0, 0.0)));
    route.change_layer(TOP, Through::All);
    assert_eq!(route.fix(), Fixed::GoesOn);
    route.move_to(at((20.0, 0.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    assert_eq!(vias_of(&route.command().unwrap()), 3);
}

#[test]
fn a_via_with_no_room_leaves_the_track_as_it_was() {
    // Copper of another net all around the place where the via is asked for.
    let wall = Pad {
        size: (mm(3.0), mm(3.0)),
        ..pad(2, (6.0, 0.0))
    };
    let board = with_pads(vec![pad(1, (0.0, 0.0)), wall]);
    let mut route = start_with(
        &board,
        (0.0, 0.0),
        Options {
            mode: Mode::Stop,
            ..Options::on(TOP)
        },
    );
    route.change_layer(BOTTOM, Through::All);
    let preview = route.move_to(at((6.0, 0.0)));
    assert!(
        preview.head.vias.iter().all(|via| via.at.x < mm(4.0)),
        "the via keeps out of the copper"
    );
    assert!(!route.is_done());
    assert_eq!(route.layer(), TOP);
}

/// The pads of the pair "D_P" and "D_N" at both ends, 0.6 mm apart.
fn pair_board() -> Board {
    let small = |net, place| Pad {
        size: (mm(0.25), mm(0.25)),
        ..pad(net, place)
    };
    let pads = vec![small(1, (0.0, 0.3)), small(2, (0.0, -0.3))];
    let mut board = with_pads(pads);
    let nets = Arc::make_mut(&mut board.nets);
    (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
    board
}

fn start_pair(board: &Board) -> PairRoute {
    let options = Options {
        reach: mm(0.2),
        ..Options::on(TOP)
    };
    PairRoute::start(world(board), at((0.0, 0.3)), options).unwrap()
}

#[test]
fn a_pair_goes_on_through_a_pair_of_vias_and_takes_them_back_together() {
    let board = pair_board();
    let mut pair = start_pair(&board);
    assert_eq!(pair.reachable_layers(Through::All), [LayerId(1), LayerId(2), BOTTOM]);
    pair.move_to(at((6.0, 0.0)));
    pair.change_layer(INNER, Through::All);
    assert_eq!(pair.move_to(at((6.0, 0.0))).head.vias.len(), 2);
    assert_eq!(pair.fix(), Fixed::GoesOn);
    assert_eq!(pair.layer(), INNER);
    // Both go on together from the vias, on the new layer.
    let preview = pair.move_to(at((12.0, 0.0)));
    assert!(preview.head.tracks.iter().all(|track| track.layer == INNER));
    assert!(
        [NetId(1), NetId(2)]
            .iter()
            .all(|&net| preview.head.tracks.iter().any(|t| t.net == net))
    );
    // Back to the first layer, without the vias, still on its way.
    assert!(pair.take_back());
    assert_eq!(pair.layer(), TOP);
    assert!(pair.preview().fixed.vias.is_empty());
    assert!(!pair.is_done());
    pair.change_layer(BOTTOM, Through::All);
    pair.move_to(at((6.0, 0.0)));
    assert_eq!(pair.fix(), Fixed::GoesOn);
    pair.move_to(at((12.0, 0.0)));
    assert_eq!(pair.fix(), Fixed::GoesOn);
    assert_eq!(vias_of(&pair.command().unwrap()), 2);
}

#[test]
fn a_pair_of_vias_with_no_room_leaves_the_pair_as_it_was() {
    let mut board = pair_board();
    let wall = Pad {
        size: (mm(3.0), mm(3.0)),
        ..pad(3, (6.0, 0.0))
    };
    Arc::make_mut(&mut board.footprints).push(Arc::new(common::sketch::part((0.0, 0.0), vec![wall])));
    let mut pair = start_pair(&board);
    pair.set_mode(Mode::Stop);
    pair.change_layer(BOTTOM, Through::All);
    pair.move_to(at((6.0, 0.0)));
    // Whatever the click gives, the pair stays on its way on the first layer until the vias have room.
    pair.fix();
    let preview = pair.preview();
    assert!(!pair.is_done());
    assert!(
        preview
            .fixed
            .vias
            .iter()
            .chain(&preview.head.vias)
            .all(|via| via.at.x < mm(4.0))
    );
}

#[test]
fn a_chosen_via_goes_in_from_there_on_and_the_rules_take_over_again() {
    let board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (20.0, 0.0))]);
    let mut route = start(&board, (0.0, 0.0));
    let next = |route: &Route| {
        let via = route.preview().head.vias[0].clone();
        (via.size, via.drill)
    };
    route.move_to(at((5.0, 0.0)));
    route.change_layer(BOTTOM, Through::All);
    let usual = next(&route);
    route.set_via(Some((mm(1.0), mm(0.5))));
    assert_eq!(next(&route), (mm(1.0), mm(0.5)));
    route.set_via(None);
    assert_eq!(next(&route), usual);
}

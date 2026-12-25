//! Changing layer in the middle of a track: a via goes in at the head and the route goes on from it on the
//! new layer. Where no via can go, the route stays as it was. Taking the click back takes the via and the layer
//! change back together. It is all one route, laid as one step.

mod common;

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

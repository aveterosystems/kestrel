//! Clicks that leave the last leg on the pointer.

mod common;

use common::sketch::{at, pad, track};
use common::*;
use ecad_model::*;
use ecad_route::{Corners, Fixed, Mode, Options, Preview, Through};

#[test]
fn the_last_leg_goes_on_with_the_pointer() {
    let mut route = start(&board(), (0.0, 0.0));
    let shown = route.move_to(at((8.0, 3.0))).head.tracks;
    let [first, last] = &shown[..] else { panic!("{shown:?}") };
    assert!(route.leaves_last_leg());
    assert_eq!(route.fix_but_last_leg(), Fixed::GoesOn);
    // With the pointer where it was, nothing has moved.
    let preview = route.move_to(at((8.0, 3.0)));
    assert_eq!(through(&preview.fixed.tracks), through(&[*first]));
    assert_eq!(through(&preview.head.tracks), through(&[*last]));
    // By itself it is laid by the next click.
    assert!(!route.leaves_last_leg());
    assert_eq!(route.fix_but_last_leg(), Fixed::GoesOn);
    let all = route.move_to(at((8.0, 3.0))).fixed.tracks;
    assert_eq!(through(&all), through(&shown));

    assert!(route.take_back() && route.take_back());
    assert!(!route.take_back());
}

#[test]
fn behind_a_round_corner_it_starts_where_the_arc_ends() {
    let options = Options {
        corners: Corners::Rounded,
        ..Options::on(TOP)
    };
    let mut route = start_with(&board(), (0.0, 0.0), options);
    let shown = route.move_to(at((8.0, 3.0))).head.tracks;
    let [_, arc, last] = &shown[..] else {
        panic!("{shown:?}")
    };
    assert!(matches!(arc.shape, TrackShape::Arc(_)));
    route.fix_but_last_leg();
    let preview = route.move_to(at((8.0, 3.0)));
    assert_eq!(through(&preview.fixed.tracks), through(&shown[..2]));
    assert_eq!(through(&preview.head.tracks), through(&[*last]));
}

#[test]
fn a_way_that_arrives_or_ends_with_a_via_is_laid_whole() {
    let mut route = start(&with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (8.0, 3.0))]), (0.0, 0.0));
    assert!(route.move_to(at((8.0, 3.0))).arrives);
    assert!(!route.leaves_last_leg());
    assert_eq!(route.fix_but_last_leg(), Fixed::Arrived);

    let mut route = start(&board(), (0.0, 0.0));
    route.move_to(at((8.0, 3.0)));
    let end = route.change_layer(BOTTOM, Through::All).end;
    assert!(!route.leaves_last_leg());
    assert_eq!(route.fix_but_last_leg(), Fixed::GoesOn);
    let fixed = route.preview().fixed;
    assert_eq!((fixed.vias.len(), through(&fixed.tracks).last()), (1, Some(&end)));
}

/// Two lines in the way, one across each leg: a click pushes only what the leg it lays has to push.
#[test]
fn only_what_the_laid_part_pushes_is_moved() {
    let mut board = with_pads(vec![
        pad(1, (0.0, 0.0)),
        pad(2, (-8.0, 2.0)),
        pad(2, (8.0, 2.0)),
        pad(3, (-8.0, 6.5)),
        pad(3, (8.0, 6.5)),
    ]);
    board.tracks = vec![
        track(2, 0, (-8.0, 2.0), (8.0, 2.0)),
        track(3, 0, (-8.0, 6.5), (8.0, 6.5)),
    ]
    .into();
    let options = Options {
        mode: Mode::Push,
        ..Options::on(TOP)
    };
    let pushes = |preview: &Preview, net| preview.pushed.tracks.iter().any(|t| t.net == NetId(net));
    let mut route = start_with(&board, (0.0, 0.0), options);
    let whole = route.move_to(at((3.0, 8.0)));
    assert!(
        route.leaves_last_leg() && pushes(&whole, 2) && pushes(&whole, 3),
        "{whole:?}"
    );
    route.fix_but_last_leg();
    // Back where the first leg ends, only the first line is still pushed.
    let end = *through(&route.preview().fixed.tracks).last().unwrap();
    let back = route.move_to(end);
    assert!(pushes(&back, 2) && !pushes(&back, 3), "{back:?}");
}

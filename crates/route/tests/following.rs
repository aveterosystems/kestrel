//! What the head looks like for a place of the pointer, on boards where nothing is in the way.

mod common;

use common::sketch::{at, pad, track, via};
use common::*;
use ecad_model::*;
use ecad_route::{Corners, *};

#[test]
fn it_starts_in_the_middle_of_a_pad_with_its_net_and_the_width_of_its_class() {
    let route = start(&with_pads(vec![pad(2, (10.0, 10.0))]), (10.3, 9.8));
    assert_eq!((route.net(), route.layer(), route.width()), (NetId(2), TOP, mm(0.2)));
    assert_eq!(route.preview().end, at((10.0, 10.0)));
}

#[test]
fn it_starts_on_the_middle_line_of_a_track_and_at_its_end_when_that_is_near() {
    let board = with_tracks(vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))]);
    assert_eq!(start(&board, (4.0, 0.05)).preview().end, at((4.0, 0.0)));
    assert_eq!(start(&board, (9.98, 0.05)).preview().end, at((10.0, 0.0)));
}

#[test]
fn it_starts_on_an_arc_where_the_pointer_is() {
    // Half a circle of 3 mm around (3, 0), and a pointer a little outside its top.
    let board = with_tracks(vec![bow((0.0, 0.0), (3.0, 3.0), (6.0, 0.0))]);
    let from = start(&board, (3.0, 3.05)).preview().end;
    assert!(from.distance(at((3.0, 3.0))) < 3.0, "{from:?}");
}

#[test]
fn it_starts_on_nothing_without_a_net() {
    let mut route = start(&board(), (1.0, 1.0));
    assert_eq!(route.net(), NetId::NONE);
    let head = route.move_to(at((2.0, 1.0))).head;
    assert_eq!(through(&head.tracks), places(&[(1.0, 1.0), (2.0, 1.0)]));
}

#[test]
fn a_pad_on_the_other_side_takes_the_route_there() {
    let mut far = pad(1, (0.0, 0.0));
    far.layers = common::sketch::on(&[3]);
    assert_eq!(start(&with_pads(vec![far]), (0.0, 0.0)).layer(), BOTTOM);
}

#[test]
fn it_says_why_it_cannot_start() {
    let near = with_tracks(vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))]);
    let refusal = |from, options| Route::start(world(&near), at(from), options).err();
    assert_eq!(
        refusal((0.0, 5.0), Options::on(LayerId(EDGE))),
        Some(Refusal::NotCopper)
    );
    let Some(Refusal::NoRoom(clash)) = refusal((5.0, 0.35), Options::on(TOP)) else {
        panic!()
    };
    // The middle lines are 0.35 mm apart, which leaves 0.15 mm between the tracks.
    assert_eq!((clash.found, clash.wanted), (mm(0.15), mm(0.2)));
    let marking = Options {
        mode: Mode::Mark,
        ..Options::on(TOP)
    };
    assert_eq!(refusal((5.0, 0.35), marking), None);
}

#[test]
fn it_goes_in_steps_of_45_degrees_the_way_the_pointer_went() {
    let mut route = start(&board(), (0.0, 0.0));
    let head = route.move_to(at((10.0, 4.0))).head;
    assert_eq!(through(&head.tracks), places(&[(0.0, 0.0), (6.0, 0.0), (10.0, 4.0)]));
    let head = route.switch_posture().head;
    assert_eq!(through(&head.tracks), places(&[(0.0, 0.0), (4.0, 4.0), (10.0, 4.0)]));

    let mut route = start(&board(), (0.0, 0.0));
    for step in 1..=4 {
        route.move_to(at((step as f64, step as f64)));
    }
    let head = route.move_to(at((10.0, 4.0))).head;
    assert_eq!(through(&head.tracks), places(&[(0.0, 0.0), (4.0, 4.0), (10.0, 4.0)]));
}

#[test]
fn other_corners_can_be_chosen() {
    let mut route = start(&board(), (0.0, 0.0));
    route.move_to(at((10.0, 4.0)));
    let head = route.set_corners(Corners::Ninety).head;
    assert_eq!(through(&head.tracks), places(&[(0.0, 0.0), (10.0, 0.0), (10.0, 4.0)]));
    let head = route.switch_posture().head;
    assert_eq!(through(&head.tracks), places(&[(0.0, 0.0), (0.0, 4.0), (10.0, 4.0)]));
    let head = route.set_corners(Corners::Free).head;
    assert_eq!(through(&head.tracks), places(&[(0.0, 0.0), (10.0, 4.0)]));
}

#[test]
fn arcs_take_the_place_of_corners_and_leave_both_legs_smoothly() {
    let mut route = start(&board(), (0.0, 0.0));
    route.move_to(at((10.0, 4.0)));
    let head = route.set_corners(Corners::Rounded).head;
    let [_, bow, _] = &head.tracks[..] else {
        panic!("{:?}", head.tracks)
    };
    let TrackShape::Arc(arc) = bow.shape else {
        panic!("{bow:?}")
    };
    let slant = (1.5 / 2f64.sqrt() * 1e6).round() as Nm;
    assert_eq!(arc.start, at((4.5, 0.0)));
    assert_eq!(arc.end, Point::new(mm(6.0) + slant, slant));
    // The middle of the circle is straight below the start, as far from there as from the end.
    let radius = 1.5e6 / (22.5f64.to_radians()).tan();
    let middle = Point::new(arc.start.x, radius.round() as Nm);
    for place in [arc.mid, arc.end] {
        assert!((middle.distance(place) - radius).abs() < 3.0, "{place:?}");
    }
    assert_eq!(through(&head.tracks).last(), Some(&at((10.0, 4.0))));
}

#[test]
fn it_ends_in_the_middle_of_what_is_under_the_pointer() {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0)), pad(2, (0.0, 20.0))]);
    board.vias = vec![via(1, (0, 3), (10.0, 5.0))].into();
    board.tracks = vec![track(1, 0, (20.0, -5.0), (20.0, 5.0))].into();
    let mut route = start(&board, (0.0, 0.0));
    let preview = route.move_to(at((10.3, 0.2)));
    assert!(preview.arrives);
    assert_eq!(
        (preview.end, preview.on),
        (at((10.0, 0.0)), Some(ecad_rules::ItemId::Pad(1, 0)))
    );
    let preview = route.move_to(at((10.1, 5.2)));
    assert_eq!(
        (preview.end, preview.on),
        (at((10.0, 5.0)), Some(ecad_rules::ItemId::Via(0)))
    );
    let preview = route.move_to(at((20.05, 3.0)));
    assert_eq!(
        (preview.end, preview.on),
        (at((20.0, 3.0)), Some(ecad_rules::ItemId::Track(0)))
    );
    assert_eq!(route.move_to(at((15.0, 3.0))).on, None);
}

//! Neck-downs on the way: out of and into pads too narrow or too close together for the full width.

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::sketch::{At, at, pad};
use common::*;
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_edit::History;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::{NetRange, Rules, shape::Strokes};

/// 0.25 mm by 1.2 mm, long up and down.
fn slim(net: u32, place: At) -> Pad {
    Pad {
        shape: PadShape::Rect,
        size: (mm(0.25), mm(1.2)),
        ..pad(net, place)
    }
}

/// Two rows of three slim pads 0.5 mm apart, the middle ones of net 1, which is to be 0.4 mm wide and at least
/// 0.35 mm. The full width has room 0.14 mm from the end of a pad.
fn rows(longest: f64) -> Board {
    let row = |y: f64| [(3, -0.5), (1, 0.0), (4, 0.5)].map(|(net, x)| slim(net, (x, y)));
    let mut board = with_pads([row(0.0), row(8.0)].concat());
    let mut own = world(&board).rules().net_rules(NetId(1));
    own.track_width = NetRange {
        min: Some(mm(0.35)),
        usual: Some(mm(0.4)),
        max: None,
    };
    own.routing.neck = Some(NeckDown {
        width: mm(0.2),
        longest: mm(longest),
    });
    let done = world(&board).rules().change_nets(&[(NetId(1), own)]).unwrap();
    (board.custom_rules, board.net_routing) = (done.custom_rules, done.net_routing);
    board
}

/// What the checks say of a board of its copper.
fn faults(board: &Board) -> Vec<Finding> {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    let rules = Rules::new(board, &DesignSettings::default(), none);
    let found = Checked::new(rules, &Progress::default()).unwrap().findings();
    let of_tracks = [
        Kind::Clearance,
        Kind::Short,
        Kind::TrackWidth,
        Kind::NeckDownLength,
        Kind::TracksCrossing,
        Kind::ConnectionWidth,
    ];
    found.into_iter().filter(|f| of_tracks.contains(&f.kind)).collect()
}

fn laid(board: &Board, route: &Route) -> Board {
    let mut history = History::new(board.clone());
    history.apply(&route.command().unwrap()).unwrap();
    history.board().clone()
}

fn widths(tracks: &[Track]) -> Vec<Nm> {
    tracks.iter().map(|track| track.width).collect()
}

fn in_mode(board: &Board, mode: Mode) -> Route {
    let options = Options {
        mode,
        ..Options::on(TOP)
    };
    start_with(board, (0.0, 0.0), options)
}

#[test]
fn a_track_leaves_and_reaches_tight_pads_on_its_neck_down() {
    let board = rows(0.5);
    for mode in [Mode::WalkAround, Mode::Stop, Mode::Push, Mode::Mark] {
        let mut route = in_mode(&board, mode);
        let preview = route.move_to(at((0.0, 8.0)));
        assert!(preview.arrives, "{mode:?}");
        assert_eq!(preview.end, at((0.0, 8.0)));
        assert_eq!(widths(&preview.head.tracks), [0.2, 0.4, 0.2].map(mm), "{mode:?}");
        through(&preview.head.tracks);
        assert_eq!(route.fix(), Fixed::Arrived);
        let done = laid(&board, &route);
        assert_eq!(done.tracks.len(), 3);
        if mode != Mode::Mark {
            assert_eq!(faults(&done), [], "{mode:?}");
        }
    }
}

#[test]
fn one_click_is_taken_back_as_one() {
    let mut route = in_mode(&rows(0.5), Mode::WalkAround);
    route.move_to(at((0.0, 4.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(widths(&route.preview().fixed.tracks), [0.2, 0.4].map(mm));
    route.move_to(at((0.0, 8.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    assert!(route.take_back());
    assert!(!route.is_done());
    assert_eq!(route.width(), mm(0.4));
    assert_eq!(route.preview().fixed.tracks.len(), 2);
    assert!(route.take_back() && !route.take_back());
    assert_eq!(widths(&route.preview().head.tracks), [0.2, 0.4, 0.2].map(mm));
}

#[test]
fn nothing_is_laid_before_the_neck_down_ends() {
    let mut route = in_mode(&rows(0.5), Mode::WalkAround);
    let preview = route.move_to(at((0.0, 0.3)));
    assert_eq!(preview.head, Laid::default());
    assert_eq!(route.fix(), Fixed::Nothing);
    route.move_to(at((0.0, 8.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
}

#[test]
fn a_neck_down_that_would_be_too_long_is_not_laid() {
    // The full width has room only 0.14 mm from the pad.
    let refused = Route::start(world(&rows(0.1)), at((0.0, 0.0)), Options::on(TOP));
    assert!(matches!(refused, Err(Refusal::NoRoom(_))));
    let mut route = in_mode(&rows(0.15), Mode::WalkAround);
    route.move_to(at((0.0, 8.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
}

#[test]
fn a_pad_with_room_for_the_full_width_gets_it() {
    let mut board = rows(0.5);
    // Without neighbours, and wide enough.
    board.footprints = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (0.0, 8.0))]).footprints;
    let mut route = in_mode(&board, Mode::WalkAround);
    route.move_to(at((0.0, 8.0)));
    assert_eq!(widths(&route.preview().head.tracks), [mm(0.4)]);
    // One that is narrower than the track gets a neck-down although there is room.
    board.footprints = with_pads(vec![pad(1, (0.0, 0.0)), slim(1, (0.0, 8.0))]).footprints;
    let mut route = in_mode(&board, Mode::WalkAround);
    route.move_to(at((0.0, 8.0)));
    assert_eq!(widths(&route.preview().head.tracks), [0.4, 0.2].map(mm));
}

#[test]
fn a_wide_track_is_as_wide_as_the_pins_it_leaves_and_reaches() {
    // Pins 0.25 mm wide with 0.25 mm between them, and nothing said about a neck-down.
    let mut board = rows(0.5);
    board.net_routing = Arc::default();
    for mode in [Mode::WalkAround, Mode::Stop, Mode::Push, Mode::Mark] {
        let mut route = in_mode(&board, mode);
        route.set_width(Some(mm(1.0)));
        let head = route.move_to(at((0.0, 8.0))).head;
        assert_eq!(
            widths(&head.tracks),
            [0.35, 1.0, 0.35].map(mm),
            "{mode:?}: no less than the rules allow"
        );
        assert_eq!(route.fix(), Fixed::Arrived);
        assert_eq!(faults(&laid(&board, &route)), [], "{mode:?}");
    }
    board.custom_rules = None;
    let mut route = in_mode(&board, Mode::WalkAround);
    route.set_width(Some(mm(1.0)));
    route.move_to(at((0.0, 8.0)));
    assert_eq!(widths(&route.preview().head.tracks), [0.25, 1.0, 0.25].map(mm));
}

#[test]
fn between_two_close_pads_it_never_goes_back() {
    // Pads 1 mm by 1 mm with 0.3 mm between them, and a track of 1.5 mm.
    let board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (1.3, 0.0))]);
    let mut route = in_mode(&board, Mode::WalkAround);
    route.set_width(Some(mm(1.5)));
    let head = route.move_to(at((1.3, 0.0))).head;
    let long = |track: &Track| match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(_) => f64::INFINITY,
    };
    assert_eq!(head.tracks.iter().map(long).sum::<f64>(), 1_300_000.0);
}

#[test]
fn it_finishes_by_itself_through_neck_downs() {
    let board = rows(0.5);
    let mut route = in_mode(&board, Mode::WalkAround);
    let connected = Connectivity::new(&board);
    route.finish(&connected, &Arc::new(AtomicBool::new(false))).unwrap();
    let done = laid(&board, &route);
    assert_eq!(faults(&done), []);
    assert_eq!(Connectivity::new(&done).missing_on(NetId(1)), 0);
}

#[test]
fn it_leaves_a_pad_through_a_via_and_reaches_the_next_from_one() {
    let board = rows(0.5);
    let mut route = in_mode(&board, Mode::WalkAround);
    route.move_to(at((0.0, 3.0)));
    route.change_layer(BOTTOM, Through::All);
    assert_eq!(route.fix(), Fixed::GoesOn);
    route.move_to(at((0.0, 5.0)));
    route.change_layer(TOP, Through::All);
    assert_eq!(route.fix(), Fixed::GoesOn);
    route.move_to(at((0.0, 8.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let done = laid(&board, &route);
    assert_eq!(done.vias.len(), 2);
    assert_eq!(widths(&done.tracks), [0.2, 0.4, 0.4, 0.4, 0.2].map(mm));
    assert_eq!(faults(&done), []);
}

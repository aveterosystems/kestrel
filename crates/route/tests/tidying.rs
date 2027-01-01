//! Tidying tracks on a board with known spare pieces, against what KiCad's `TRACKS_CLEANER` does with them.

mod common;

use std::sync::Arc;

use common::sketch::{self, at};
use common::*;
use ecad_edit::History;
use ecad_model::*;
use ecad_route::{TidyKind, Tidying, tidy_tracks};

/// Two pads of net 1, 10 mm apart, joined by three tracks in a line, one of them twice, with a stub off the first
/// joint, a track of no length, and a loose track of its own.
fn untidy() -> Board {
    let pads = vec![sketch::pad(1, (0.0, 0.0)), sketch::pad(1, (10.0, 0.0))];
    let t = |a, b| sketch::track(1, 0, a, b);
    Board {
        footprints: Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]),
        tracks: Arc::new(vec![
            t((0.0, 0.0), (3.0, 0.0)),
            t((3.0, 0.0), (6.0, 0.0)),
            t((6.0, 0.0), (10.0, 0.0)),
            t((6.0, 0.0), (3.0, 0.0)),
            t((3.0, 0.0), (3.0, 2.0)),
            t((5.0, 5.0), (5.0, 5.0)),
            t((20.0, 0.0), (22.0, 0.0)),
        ]),
        ..board()
    }
}

fn kinds(done: &[ecad_route::Tidied], kind: TidyKind) -> usize {
    done.iter().filter(|d| d.kind == kind).count()
}

#[test]
fn spare_tracks_go_and_what_is_left_in_a_line_becomes_one() {
    let board = untidy();
    let tidy = tidy_tracks(&board, Tidying::default());
    assert_eq!(kinds(&tidy.done, TidyKind::NoLength), 1);
    assert_eq!(kinds(&tidy.done, TidyKind::TwiceTrack), 1);
    // The stub and the loose track, whose both ends lead nowhere.
    assert_eq!(kinds(&tidy.done, TidyKind::Dangling), 2);
    // Only once the stub is gone are the three in a line joined, as KiCad joins again after removing.
    assert_eq!(kinds(&tidy.done, TidyKind::Joined), 2);
    let mut history = History::new(board);
    history.apply(&tidy.command.unwrap()).unwrap();
    let tracks = &history.board().tracks;
    assert_eq!(tracks.len(), 1);
    let (a, b) = ends(&tracks[0]);
    assert_eq!((a.min(b), a.max(b)), (at((0.0, 0.0)), at((10.0, 0.0))));
    assert_eq!(history.labels().last(), Some("Tidy tracks"));
    history.undo();
    assert_eq!(history.board().tracks.len(), 7);
}

#[test]
fn each_kind_can_be_left_alone() {
    let board = untidy();
    // Tracks twice in one place go whatever is chosen, as in KiCad.
    let nothing = Tidying {
        vias: false,
        tracks: false,
        dangling: false,
    };
    let tidy = tidy_tracks(&board, nothing);
    assert_eq!(tidy.done.len(), 1);
    assert_eq!(kinds(&tidy.done, TidyKind::TwiceTrack), 1);
    let no_stubs = Tidying {
        dangling: false,
        ..Tidying::default()
    };
    // The stub makes the first joint a place where three meet, so only the second is joined.
    let tidy = tidy_tracks(&board, no_stubs);
    assert_eq!(kinds(&tidy.done, TidyKind::Joined), 1);
}

#[test]
fn locked_tracks_tracks_of_other_widths_and_bends_stay() {
    let mut board = untidy();
    let tracks = Arc::make_mut(&mut board.tracks);
    tracks[6].locked = true;
    tracks[2].width = mm(0.3);
    tracks[1] = sketch::track(1, 0, (3.0, 0.0), (6.0, 0.5));
    tracks[3] = sketch::track(1, 0, (6.0, 0.5), (6.0, 0.0));
    let tidy = tidy_tracks(&board, Tidying::default());
    assert_eq!(kinds(&tidy.done, TidyKind::Joined), 0);
    assert!(
        !tidy
            .done
            .iter()
            .any(|d| d.at == at((20.0, 0.0)) || d.at == at((22.0, 0.0)))
    );
}

#[test]
fn vias_twice_in_one_place_and_vias_in_through_pads_go() {
    let mut board = untidy();
    let through = Pad {
        kind: PadKind::Through,
        layers: sketch::on(&[0, 1, 2, 3]),
        drill: Some((mm(0.5), mm(0.5))),
        ..sketch::pad(2, (0.0, 0.0))
    };
    board.footprints = Arc::new(vec![Arc::new(sketch::part((30.0, 0.0), vec![through]))]);
    board.tracks = Arc::new(Vec::new());
    board.vias = Arc::new(vec![
        sketch::via(1, (0, 3), (0.0, 10.0)),
        sketch::via(1, (0, 3), (0.0, 10.0)),
        sketch::via(2, (0, 3), (30.0, 0.0)),
        sketch::via(2, (0, 3), (40.0, 0.0)),
        sketch::via(3, (0, 3), (40.0, 0.0)),
    ]);
    let only_vias = Tidying {
        tracks: false,
        dangling: false,
        ..Tidying::default()
    };
    let tidy = tidy_tracks(&board, only_vias);
    // As in KiCad, whatever their nets, and the last of each stays.
    assert_eq!(kinds(&tidy.done, TidyKind::TwiceVia), 2);
    assert_eq!(kinds(&tidy.done, TidyKind::ViaInPad), 1);
    let mut history = History::new(board);
    history.apply(&tidy.command.unwrap()).unwrap();
    let nets: Vec<NetId> = history.board().vias.iter().map(|v| v.net).collect();
    assert_eq!(nets, [NetId(1), NetId(3)]);
    assert_eq!(history.board().vias[1].at, at((40.0, 0.0)));
}

#[test]
fn a_tidy_board_has_nothing_to_do() {
    let board = with_tracks(vec![sketch::track(1, 0, (0.0, 0.0), (1.0, 0.0))]);
    let no_stubs = Tidying {
        dangling: false,
        ..Tidying::default()
    };
    assert!(tidy_tracks(&board, no_stubs).command.is_none());
}

#[test]
fn a_track_from_a_via_goes_when_it_only_ends_in_the_copper_the_via_stands_in() {
    let gone = |via: sketch::At| {
        let mut board = with_tracks(vec![sketch::track(1, 0, via, (1.0, 0.0))]);
        board.zones = Arc::new(vec![Arc::new(sketch::zone(1, 0, &[((-1.0, -1.0), (3.0, 3.0))]))]);
        board.vias = Arc::new(vec![sketch::via(1, (0, 1), via)]);
        kinds(&tidy_tracks(&board, Tidying::default()).done, TidyKind::Dangling)
    };
    assert_eq!(gone((0.0, 0.0)), 1);
    // The via outside the area needs it.
    assert_eq!(gone((-2.0, 0.0)), 0);
}

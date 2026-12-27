//! Tracks that stay joined to the parts that are moved.

mod common;

use std::sync::Arc;

use common::sketch::{At, at, on, pad, part, track, via};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::{Command, Item, Pivot};
use ecad_model::*;
use ecad_route::*;

const PART: Item = Item::Footprint(0);

/// Each pad is in a part of its own, but for the first ones, which make up the part that is moved.
fn with_part(own: Vec<Pad>, others: Vec<Pad>, tracks: Vec<Track>) -> Board {
    let mut board = with_pads(others);
    Arc::make_mut(&mut board.footprints).insert(0, Arc::new(part((0.0, 0.0), own)));
    board.tracks = tracks.into();
    board
}

fn attached(board: &Board, mode: Mode) -> Attached {
    Attached::to(world(board), &[PART], mode).unwrap()
}

/// The board once the part and what is attached to it are somewhere else, and how many tracks had no room.
fn moved(board: &Board, by: At, mode: Mode) -> (Board, usize) {
    after(board, None, by, mode)
}

fn after(board: &Board, turn: Option<Command>, by: At, mode: Mode) -> (Board, usize) {
    let mut attached = attached(board, mode);
    let items: Vec<Item> = [PART].iter().chain(attached.whole()).copied().collect();
    let turned = turn.map_or(board.clone(), |turn| {
        let turn = match turn {
            Command::Rotate { angle, about, .. } => Command::Rotate {
                items: items.clone(),
                angle,
                about,
            },
            Command::TurnOver { about, .. } => Command::TurnOver {
                items: items.clone(),
                about,
            },
            other => other,
        };
        turn.on(board).unwrap().board
    });
    let brought = attached.move_to(&turned, at(by));
    let board = Command::Move { items, by: at(by) }.on(&turned).unwrap().board;
    let laid = brought.command().map(|command| command.on(&board).unwrap().board);
    (laid.unwrap_or(board), brought.open)
}

fn missing(board: &Board) -> usize {
    Connectivity::new(board).missing()
}

fn is_even(track: &Track) -> bool {
    let d = ends(track).1 - ends(track).0;
    d.x == 0 || d.y == 0 || d.x.abs() == d.y.abs()
}

#[test]
fn a_track_follows_a_part_in_45_degree_legs() {
    let board = with_part(
        vec![pad(1, (0.0, 0.0))],
        vec![pad(1, (10.0, 0.0))],
        vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))],
    );
    let (now, open) = moved(&board, (0.0, 3.0), Mode::WalkAround);
    assert_eq!((open, missing(&now)), (0, 0));
    assert!(now.tracks.iter().all(is_even), "{:?}", now.tracks);
    let ends: Vec<Point> = now.tracks.iter().flat_map(|t| [ends(t).0, ends(t).1]).collect();
    assert!(ends.contains(&at((0.0, 3.0))) && ends.contains(&at((10.0, 0.0))));
}

#[test]
fn nothing_changes_when_the_part_is_put_back() {
    let board = with_part(
        vec![pad(1, (0.0, 0.0))],
        vec![pad(1, (10.0, 0.0))],
        vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))],
    );
    let mut attached = attached(&board, Mode::WalkAround);
    assert_eq!(attached.move_to(&board, Point::ZERO), Brought::default());
    assert_ne!(attached.move_to(&board, at((1.0, 0.0))), Brought::default());
    assert_eq!(attached.move_to(&board, Point::ZERO), Brought::default());
}

#[test]
fn only_the_part_up_to_a_branch_is_laid_again() {
    let mut board = with_part(
        vec![pad(1, (0.0, 0.0))],
        vec![pad(1, (10.0, 0.0)), pad(1, (5.0, 5.0))],
        vec![
            track(1, 0, (0.0, 0.0), (10.0, 0.0)),
            track(1, 0, (5.0, 0.0), (5.0, 5.0)),
        ],
    );
    let (now, _) = moved(&board, (-2.0, 1.0), Mode::WalkAround);
    assert_eq!(missing(&now), 0);
    let has = |board: &Board, a, b| board.tracks.iter().any(|t| ends(t) == (at(a), at(b)));
    assert!(has(&now, (5.0, 0.0), (10.0, 0.0)) && has(&now, (5.0, 0.0), (5.0, 5.0)));
    // With both ends of the track on the part, only the branch between them has to stay.
    board.footprints = with_part(
        vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0))],
        vec![pad(1, (5.0, 5.0))],
        vec![],
    )
    .footprints;
    let (now, open) = moved(&board, (0.0, -2.0), Mode::WalkAround);
    assert_eq!((open, missing(&now)), (0, 0));
    assert!(has(&now, (5.0, 0.0), (5.0, 5.0)));
    assert!(!has(&now, (5.0, 0.0), (10.0, 0.0)) && !has(&now, (0.0, 0.0), (5.0, 0.0)));
}

#[test]
fn a_track_that_runs_through_a_pad_follows_on_both_sides() {
    let board = with_part(
        vec![pad(1, (5.0, 0.0))],
        vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0))],
        vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))],
    );
    let (now, open) = moved(&board, (0.0, 2.0), Mode::WalkAround);
    assert_eq!((open, missing(&now)), (0, 0));
    assert!(now.tracks.iter().all(is_even), "{:?}", now.tracks);
}

#[test]
fn tracks_within_a_part_and_its_fan_out_go_along_as_they_are() {
    let mut board = with_part(
        vec![pad(1, (0.0, 0.0)), pad(1, (3.0, 0.0)), pad(2, (0.0, 3.0))],
        vec![pad(2, (20.0, 0.0))],
        vec![
            track(1, 0, (0.0, 0.0), (1.0, 1.0)),
            track(1, 0, (1.0, 1.0), (2.0, 1.0)),
            track(1, 0, (2.0, 1.0), (3.0, 0.0)),
            track(2, 0, (0.0, 3.0), (0.0, 5.0)),
        ],
    );
    board.vias = vec![via(2, (0, 3), (0.0, 5.0))].into();
    let mut whole = attached(&board, Mode::WalkAround).whole().to_vec();
    whole.sort_unstable();
    let tracks = (0..4).map(Item::Track);
    assert_eq!(whole, tracks.chain([Item::Via(0)]).collect::<Vec<_>>());
    let (now, _) = moved(&board, (7.0, 7.0), Mode::WalkAround);
    assert_eq!(now.vias[0].at, at((7.0, 12.0)));
    assert_eq!(ends(&now.tracks[1]), (at((8.0, 8.0)), at((9.0, 8.0))));
}

#[test]
fn a_via_that_leads_on_stays_and_one_in_the_pad_goes_along() {
    let leads_on = || track(1, 3, (3.0, 0.0), (9.0, 0.0));
    let far = || Pad {
        layers: on(&[3]),
        ..pad(1, (9.0, 0.0))
    };
    let mut board = with_part(
        vec![pad(1, (0.0, 0.0))],
        vec![far()],
        vec![track(1, 0, (0.0, 0.0), (3.0, 0.0)), leads_on()],
    );
    board.vias = vec![via(1, (0, 3), (3.0, 0.0))].into();
    let (now, _) = moved(&board, (0.0, 2.0), Mode::WalkAround);
    assert_eq!((now.vias[0].at, missing(&now)), (at((3.0, 0.0)), 0));

    let mut board = with_part(vec![pad(1, (3.0, 0.0))], vec![far()], vec![leads_on()]);
    board.vias = vec![via(1, (0, 3), (3.0, 0.0))].into();
    let (now, _) = moved(&board, (0.0, 2.0), Mode::WalkAround);
    assert_eq!((now.vias[0].at, missing(&now)), (at((3.0, 2.0)), 0));
}

#[test]
fn locked_tracks_and_arcs_stay_and_are_led_to() {
    let mut locked = track(1, 0, (0.0, 0.0), (10.0, 0.0));
    locked.locked = true;
    for first in [locked, bow((0.0, 0.0), (5.0, 2.0), (10.0, 0.0))] {
        let board = with_part(vec![pad(1, (0.0, 0.0))], vec![pad(1, (10.0, 0.0))], vec![first]);
        let (now, _) = moved(&board, (-3.0, 0.0), Mode::WalkAround);
        assert_eq!(now.tracks[0], board.tracks[0]);
        assert_eq!(ends(&now.tracks[1]), (at((0.0, 0.0)), at((-3.0, 0.0))));
    }
}

#[test]
fn tracks_go_round_what_stays_what_moves_and_each_other() {
    // Two tracks side by side, and a pad of another net where the plain way of the first would be.
    let board = with_part(
        vec![pad(1, (0.0, 0.0)), pad(2, (0.0, 2.0)), pad(3, (2.0, 1.0))],
        vec![pad(1, (20.0, 0.0)), pad(2, (20.0, 2.0)), pad(4, (12.0, 4.0))],
        vec![
            track(1, 0, (0.0, 0.0), (20.0, 0.0)),
            track(2, 0, (0.0, 2.0), (20.0, 2.0)),
        ],
    );
    for by in [(0.0, 4.0), (0.0, -4.0), (3.0, 5.0), (-2.0, 1.5)] {
        let (now, open) = moved(&board, by, Mode::WalkAround);
        assert_eq!((open, missing(&now)), (0, 0), "{by:?}");
        for (n, track) in now.tracks.iter().enumerate() {
            let mine = ecad_rules::shape::track(track);
            let others = now.tracks[..n].iter().filter(|other| other.net != track.net);
            for other in others {
                assert!(!mine.touches(&ecad_rules::shape::track(other)), "{by:?}");
            }
            for part in now.footprints.iter() {
                for pad in part.pads.iter().filter(|pad| pad.net != track.net) {
                    let pad = ecad_rules::shape::pad(pad, &part.place, 0);
                    let pad = ecad_rules::shape::Outline::new(pad);
                    assert!(mine.nearest(&pad, mm(0.2) as f64 - 2.0).is_none(), "{by:?}");
                }
            }
        }
    }
}

#[test]
fn a_track_without_room_leaves_its_net_open_unless_obstacles_are_ignored() {
    // Walled in on all sides by another net.
    let wall = [(-3.0, -3.0), (3.0, -3.0), (3.0, 3.0), (-3.0, 3.0), (-3.0, -3.0)];
    let mut tracks: Vec<Track> = wall.windows(2).map(|w| track(2, 0, w[0], w[1])).collect();
    tracks.push(track(1, 0, (20.0, 0.0), (10.0, 0.0)));
    let board = with_part(vec![pad(1, (10.0, 0.0))], vec![pad(1, (20.0, 0.0))], tracks);
    let (now, open) = moved(&board, (-10.0, 0.0), Mode::WalkAround);
    assert_eq!((open, now.tracks.len()), (1, 4));
    let (now, open) = moved(&board, (-10.0, 0.0), Mode::Mark);
    assert_eq!((open, now.tracks.len()), (0, 5));
}

#[test]
fn tracks_follow_a_part_that_is_turned() {
    let board = with_part(
        vec![pad(1, (0.0, 0.0)), pad(2, (4.0, 0.0))],
        vec![pad(1, (0.0, 10.0)), pad(2, (4.0, 10.0))],
        vec![
            track(1, 0, (0.1, 0.1), (0.1, 10.0)),
            track(2, 0, (4.0, 0.0), (4.0, 10.0)),
        ],
    );
    for angle in [90.0, 180.0, -90.0, 30.0] {
        let turn = Command::Rotate {
            items: vec![],
            angle,
            about: Pivot::Point(at((2.0, 0.0))),
        };
        let (now, open) = after(&board, Some(turn), (0.0, 0.0), Mode::WalkAround);
        // Half a turn swaps the pads, and then one track is in the way of the other.
        let crossed = usize::from(angle == 180.0);
        assert_eq!((open, missing(&now)), (crossed, crossed), "{angle}");
    }
}

#[test]
fn on_the_other_side_only_drilled_pads_keep_their_tracks() {
    let drilled = Pad {
        kind: PadKind::Through,
        drill: Some((mm(0.5), mm(0.5))),
        layers: on(&[0, 1, 2, 3]),
        ..pad(1, (0.0, 0.0))
    };
    let board = with_part(
        vec![drilled, pad(2, (4.0, 0.0))],
        vec![pad(1, (0.0, 10.0)), pad(2, (4.0, 10.0))],
        vec![
            track(1, 0, (0.1, 0.1), (0.1, 10.0)),
            track(2, 0, (4.0, 0.0), (4.0, 10.0)),
        ],
    );
    let over = Command::TurnOver {
        items: vec![],
        about: Pivot::Point(at((2.0, 0.0))),
    };
    let (now, open) = after(&board, Some(over), (0.0, 0.0), Mode::WalkAround);
    assert_eq!((open, missing(&now)), (1, 1));
    assert!(now.tracks.iter().all(|t| t.net == NetId(1)));
}

#[test]
fn a_via_in_the_pad_that_lands_on_a_track_of_another_layer_is_told() {
    let mut board = with_part(
        vec![pad(1, (0.0, 0.0))],
        vec![pad(2, (20.0, 3.0))],
        vec![track(2, 3, (-10.0, 3.0), (10.0, 3.0))],
    );
    board.vias = vec![via(1, (0, 3), (0.0, 0.0))].into();
    let attached = attached(&board, Mode::WalkAround);
    let without_room = |y| attached.vias_without_room(&board, at((0.0, y)));
    assert_eq!([0.0, 1.5, 3.0, 5.0].map(without_room), [0, 0, 1, 0]);
    // One that clashed before it was moved is known already.
    board.tracks = vec![
        track(2, 3, (-10.0, 0.0), (10.0, 0.0)),
        track(2, 3, (-10.0, 3.0), (10.0, 3.0)),
    ]
    .into();
    let attached = self::attached(&board, Mode::WalkAround);
    assert_eq!(attached.vias_without_room(&board, at((0.0, 3.0))), 0);
}

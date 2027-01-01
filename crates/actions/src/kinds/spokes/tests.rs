//! Spokes that a step takes from pads, and spokes that tracks of other nets leave no room for.

use ecad_model::{Board, NetId, PadJoin, Track, mm};

use super::*;
use crate::world_of;

/// Two pads in an area of their net.
fn board() -> Board {
    let corners = [(-5., -5.), (5., -5.), (5., 5.), (-5., 5.)];
    let area = Zone {
        outline: vec![corners.map(sketch::at).to_vec()],
        clearance: mm(0.2),
        min_width: mm(0.25),
        spoke_gap: mm(0.5),
        spoke_width: mm(0.5),
        ..sketch::zone(1, 0, &[])
    };
    let pads = [(0., 0.), (-3., 3.)].map(|place| sketch::pad(1, place));
    Board {
        zones: Arc::new(vec![Arc::new(area)]),
        footprints: Arc::new(vec![Arc::new(sketch::part((0., 0.), pads.to_vec()))]),
        ..sketch::board(1, 2)
    }
}

fn filled(board: &Board) -> Board {
    let world = world_of(board, &Default::default());
    world.filled(board, None).unwrap().board().clone()
}

fn with_run<T>(board: &Board, what: impl FnOnce(&Run) -> T) -> T {
    what(&Run {
        world: &world_of(board, &Default::default()),
        schematic: &Default::default(),
        watch: Default::default(),
        length: &crate::words::mm,
    })
}

/// How many pads get back what the tracks take from them, and how many tracks there are then.
fn after(board: &Board, tracks: &[Track]) -> (usize, usize) {
    after_areas(board, board.zones.len(), tracks)
}

fn after_areas(board: &Board, old_zones: usize, tracks: &[Track]) -> (usize, usize) {
    let laid = Laid {
        tracks: tracks.to_vec(),
        ..Laid::default()
    };
    let mended = with_run(board, |run| super::after(&laid, old_zones, run).unwrap());
    (mended.mended, mended.since(board).0.len())
}

#[test]
fn what_a_step_takes_from_a_pad_is_made_up_for_and_no_more() {
    let board = filled(&board());
    // Tracks of the other net across three of the four spokes of the first pad.
    let ends = [((0.9, -2.), (0.9, 2.)), ((-1.5, 0.9), (0.9, 0.9))];
    let across = ends.map(|(from, to)| sketch::track(2, 0, from, to));
    assert_eq!(after(&board, &across), (1, 3));
    // A pad that lacked them before is not what was asked for.
    let mut starved = board;
    Arc::make_mut(&mut starved.tracks).extend(across);
    let far = sketch::track(2, 0, (3., -3.), (4., -3.));
    let starved = filled(&starved);
    assert_eq!(after(&starved, std::slice::from_ref(&far)), (0, 1));
    // But for one in an area of the same step.
    assert_eq!(after_areas(&starved, 0, &[far]), (1, 2));
}

/// A track of the other net from pad to pad, round the first pad but for one corner.
fn wound_round() -> Board {
    let mut board = board();
    let pads = [(3., -0.02), (0., -3.)].map(|place| sketch::pad(2, place));
    Arc::make_mut(&mut board.footprints).push(Arc::new(sketch::part((0., 0.), pads.to_vec())));
    let corners = [
        (3., -0.02),
        (0.9, -0.02),
        (0.9, 0.9),
        (-0.9, 0.9),
        (-0.9, -0.9),
        (0., -0.9),
        (0., -3.),
    ];
    let tracks = corners.windows(2).map(|ends| sketch::track(2, 0, ends[0], ends[1]));
    board.tracks = Arc::new(tracks.collect());
    filled(&board)
}

#[test]
fn tracks_make_room_for_the_spokes_of_a_pad_and_stay_joined() {
    let board = wound_round();
    let done = with_run(&board, |run| super::run(true, run)).unwrap();
    assert_eq!(done.said, "Mended 1 pad. Moved tracks of 2 to make room.");
    let after = done.commands[0].on(&board).unwrap().board;
    let world = world_of(&filled(&after), &Default::default());
    assert_eq!(starved(&world), []);
    assert_eq!(ecad_connect::Connectivity::new(&after).missing_on(NetId(2)), 0);
    let kept = after.tracks.iter().filter(|track| board.tracks.contains(track));
    assert_eq!(kept.count(), 0);
}

#[test]
fn tracks_stay_when_they_are_locked_or_nobody_wants_them_moved() {
    let mut board = wound_round();
    let refused = |board: &Board, move_tracks| {
        let done = with_run(board, |run| super::run(move_tracks, run)).unwrap();
        assert!(done.commands.is_empty());
        done.said
    };
    assert_eq!(
        refused(&board, false),
        "No room for more at .1 on L0. Make room beside it."
    );
    Arc::make_mut(&mut board.tracks)
        .iter_mut()
        .for_each(|track| track.locked = true);
    assert_eq!(refused(&board, true), refused(&board, false));
}

#[test]
fn a_pin_of_a_chip_is_joined_solid_and_gets_no_tracks() {
    let mut board = wound_round();
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    part.pads[1].number = "2".into();
    // Two ends, as a resistor has, keep their spokes or go without.
    let ends = with_run(&board, |run| super::run(false, run)).unwrap();
    assert!(ends.commands.is_empty(), "{}", ends.said);

    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    part.pads.push(ecad_model::Pad {
        number: "3".into(),
        ..sketch::pad(0, (-3., 0.))
    });
    let done = with_run(&board, |run| super::run(false, run)).unwrap();
    assert_eq!(done.said, "Areas join .1 solid now.");
    assert!(done.left.is_empty() && done.places.is_empty());
    let after = filled(&done.commands[0].on(&board).unwrap().board);
    assert_eq!(starved(&world_of(&after, &Default::default())), []);

    // Also where tracks could have made room.
    let moving = with_run(&board, |run| super::run(true, run)).unwrap();
    assert_eq!((moving.said, moving.commands.len()), (done.said, 1));

    // A pad with a hole is soldered by hand or in a wave, and keeps them.
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    part.pads[0].kind = ecad_model::PadKind::Through;
    let holed = with_run(&board, |run| super::run(false, run)).unwrap();
    assert!(holed.commands.is_empty(), "{}", holed.said);
}

#[test]
fn a_small_part_with_a_via_of_its_own_is_joined_by_that_alone() {
    let mut board = wound_round();
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    part.pads[1].number = "2".into();
    let ground = ecad_model::Zone {
        layers: [ecad_model::LayerId(1)].into_iter().collect(),
        ..(*board.zones[0]).clone()
    };
    Arc::make_mut(&mut board.zones).push(Arc::new(ground));
    // One in the pad, and one far off that joins both areas.
    let vias = [(0., 0.3), (4., 4.)].map(|at| sketch::via(1, (0, 1), at));
    board.vias = Arc::new(vias.to_vec());
    let board = filled(&board);
    let done = with_run(&board, |run| super::run(true, run)).unwrap();
    assert_eq!((&*done.said, done.commands.len()), ("Only vias join .1 now.", 1));
    let after = filled(&done.commands[0].on(&board).unwrap().board);
    assert_eq!(starved(&world_of(&after, &Default::default())), []);
    assert_eq!(after.tracks, board.tracks);
}

#[test]
fn a_pin_that_only_its_spoke_joins_to_the_pad_beside_it_keeps_the_spoke() {
    let mut board = board();
    let pin = |number: &str, net, at| ecad_model::Pad {
        number: number.into(),
        ..sketch::pad(net, at)
    };
    let mut pads = vec![pin("1", 1, (0., 0.)), pin("2", 1, (1.4, 0.)), pin("3", 0, (-3., 3.))];
    pads[1].kind = ecad_model::PadKind::Through;
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0., 0.), pads))]);
    // The tracks round both leave room for the spokes between them and one more, and nothing else.
    let ring = [
        (-0.75, -0.75),
        (2.15, -0.75),
        (2.15, 0.88),
        (-0.75, 0.88),
        (-0.75, -0.75),
    ];
    let ring = ring.windows(2).map(|ends| sketch::track(2, 0, ends[0], ends[1]));
    board.tracks = Arc::new(ring.collect());
    let board = filled(&board);
    let missing = |board: &Board| ecad_connect::Connectivity::new(board).missing_on(NetId(1));
    let solid = Command::JoinPads(vec![(0, 0)], Some(PadJoin::Solid))
        .on(&board)
        .unwrap();
    assert_eq!((missing(&board), missing(&filled(&solid.board))), (0, 1));
    let done = with_run(&board, |run| super::run(false, run)).unwrap();
    assert!(done.commands.is_empty(), "{}", done.said);
    assert_eq!(done.left.len(), 2);
}

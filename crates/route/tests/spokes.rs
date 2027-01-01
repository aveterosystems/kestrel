//! Tracks for the thermal spokes that pads in areas lack, on small boards filled by our filler. The design rule check
//! says whether they do the work of spokes, and that nothing else is wrong with them.

mod common;

use std::sync::Arc;

use common::sketch::{self, at};
use common::*;
use ecad_check::drc::{self, Checked, Kind, Progress};
use ecad_model::*;
use ecad_route::{Spokes, Starved, add_spokes, to_own_via};
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

const PAD: Starved = Starved {
    footprint: 0,
    pad: 0,
    zone: 0,
    layer: TOP,
    missing: 1,
};

/// Rules that ask for so many spokes.
fn rules(board: &Board, least: i64) -> Rules {
    let mut settings = DesignSettings::default();
    settings.limits.spokes = Some(least);
    Rules::new(board, &settings, |_, _, _| Strokes::default())
}

fn filled(mut board: Board) -> Board {
    let filled = ecad_fill::fill(rules(&board, 2), &Default::default()).unwrap();
    filled.put_into(&mut board, &filled.areas());
    board
}

/// A board of 10 mm by 10 mm with an area of net 1 on its top, and round pads of 1 mm of that net. Their spokes are 0.5 mm wide, reach over 0.5 mm, and stand at the corners.
fn with_area(pads: &[sketch::At], tracks: Vec<Track>) -> Board {
    let mut board = with_edge();
    let corners = [(-5., -5.), (5., -5.), (5., 5.), (-5., 5.)];
    let area = Zone {
        outline: vec![corners.map(at).to_vec()],
        clearance: mm(0.2),
        min_width: mm(0.25),
        spoke_gap: mm(0.5),
        spoke_width: mm(0.5),
        ..sketch::zone(1, 0, &[])
    };
    board.zones = Arc::new(vec![Arc::new(area)]);
    // A second pad far away, as an area that joins only one pad joins nothing.
    let others = pads.iter().chain([&(-3., 3.)]);
    let pads = others.map(|&place| Arc::new(sketch::part((0., 0.), vec![sketch::pad(1, place)])));
    board.footprints = Arc::new(pads.collect());
    board.tracks = Arc::new(tracks);
    filled(board)
}

/// The board with the tracks laid, its areas filled round them.
fn laid(board: &Board, spokes: &Spokes) -> Board {
    let mut board = board.clone();
    let tracks = spokes.joined.iter().flat_map(|(_, tracks)| tracks).cloned();
    Arc::make_mut(&mut board.tracks).extend(tracks);
    filled(board)
}

fn starved(board: &Board, least: i64) -> usize {
    let found = drc::find(&rules(board, least), Kind::StarvedThermal, &Progress::default());
    found.unwrap().len()
}

fn faults(board: &Board) -> Vec<Kind> {
    let checked = Checked::new(rules(board, 0), &Progress::default()).unwrap();
    checked.findings().iter().map(|finding| finding.kind).collect()
}

/// A track of another net that stands in the way of the two spokes on the right.
fn on_the_right() -> Track {
    sketch::track(2, 0, (0.9, -3.), (0.9, 3.))
}

#[test]
fn a_pad_with_a_track_across_two_spokes_gets_a_third() {
    let board = with_area(&[(0., 0.)], vec![on_the_right()]);
    assert_eq!(starved(&board, 3), 1);
    let spokes = add_spokes(&world(&board), &[PAD]);
    let [(PAD, tracks)] = &spokes.joined[..] else {
        panic!("{spokes:?}")
    };
    let [track] = &tracks[..] else { panic!("{tracks:?}") };
    let TrackShape::Line { start, end } = track.shape else {
        panic!()
    };
    assert_eq!((track.width, track.net, track.layer), (mm(0.5), NetId(1), TOP));
    assert_eq!(start, at((0., 0.)));
    // Straight up, down or left, out over the gap and into the copper past it.
    assert!(end.x.min(end.y.abs()) == 0 || (end.y == 0 && end.x < 0), "{end:?}");
    let long = start.distance(end);
    assert!(long > mm(1.0) as f64 && long < mm(1.5) as f64, "{long}");
    let after = laid(&board, &spokes);
    assert_eq!(starved(&after, 3), 0);
    let new = |kind: &Kind| !faults(&board).contains(kind);
    assert!(!faults(&after).iter().any(new), "{:?}", faults(&after));
}

#[test]
fn a_spoke_gets_narrower_where_there_is_less_room() {
    // Open to the left alone, between two tracks 0.2 mm wide and 1 mm apart that keep 0.2 mm.
    let above = [(0.9, 0.9), (-0.6, 0.9), (-0.9, 0.5), (-3., 0.5)];
    let wall = |side: f64| {
        let ends = above.map(|(x, y)| (x, y * side));
        [0, 1, 2].map(|n| sketch::track(2, 0, ends[n], ends[n + 1]))
    };
    let tracks = [wall(1.), wall(-1.)].concat();
    let board = with_area(&[(0., 0.)], [tracks, vec![on_the_right()]].concat());
    let spokes = add_spokes(&world(&board), &[PAD]);
    let [(_, tracks)] = &spokes.joined[..] else {
        panic!("{spokes:?}")
    };
    // The copper between them is a hair less than 0.4 mm wide, and widths go in steps of 0.05 mm.
    assert_eq!(tracks[0].width, mm(0.35));
    let new = |kind: &Kind| !faults(&board).contains(kind);
    assert!(!faults(&laid(&board, &spokes)).iter().any(new));
}

#[test]
fn a_pad_that_is_walled_in_gets_nothing() {
    let ring = [(-0.9, -0.9), (0.9, -0.9), (0.9, 0.9), (-0.9, 0.9), (-0.9, -0.9)];
    let ring = ring.windows(2).map(|ends| sketch::track(2, 0, ends[0], ends[1]));
    let board = with_area(&[(0., 0.)], ring.collect());
    let spokes = add_spokes(&world(&board), &[PAD]);
    assert_eq!((spokes.joined.len(), &spokes.left[..]), (0, &[PAD][..]));
}

#[test]
fn a_pad_gets_all_it_lacks_or_nothing() {
    let board = with_area(&[(0., 0.)], vec![on_the_right()]);
    let two = Starved { missing: 2, ..PAD };
    let spokes = add_spokes(&world(&board), &[two]);
    assert_eq!(spokes.joined[0].1.len(), 2);
    assert_eq!(starved(&laid(&board, &spokes), 3), 0);
    let many = Starved { missing: 30, ..PAD };
    let spokes = add_spokes(&world(&board), &[many]);
    assert_eq!((spokes.joined.len(), &spokes.left[..]), (0, &[many][..]));
}

#[test]
fn two_pads_in_one_place_share_a_spoke() {
    let board = with_area(&[(0., 0.), (0., 0.)], vec![on_the_right()]);
    assert_eq!(starved(&board, 3), 2);
    let other = Starved { footprint: 1, ..PAD };
    let spokes = add_spokes(&world(&board), &[PAD, other]);
    let counts: Vec<usize> = spokes.joined.iter().map(|(_, tracks)| tracks.len()).collect();
    assert_eq!(counts, [1, 0]);
    assert_eq!(starved(&laid(&board, &spokes), 3), 0);
}

#[test]
fn a_spoke_meets_its_own_net_s_vias_in_their_middle_or_not_at_all() {
    let mut board = with_area(&[(0., 0.)], vec![on_the_right()]);
    // They stand where two of the three straight ways out would end.
    let vias = [(-1.1, 0.), (0., 1.1)].map(|place| sketch::via(1, (0, 3), place));
    board.vias = Arc::new(vias.to_vec());
    let board = filled(board);
    let spokes = add_spokes(&world(&board), &[PAD]);
    assert_eq!(spokes.joined.len(), 1);
    for track in spokes.joined.iter().flat_map(|(_, tracks)| tracks) {
        for via in board.vias.iter() {
            let TrackShape::Line { start, end } = track.shape else {
                panic!()
            };
            let is_through = (start.y, end.y) == (via.at.y, via.at.y) || (start.x, end.x) == (via.at.x, via.at.x);
            let (track, via) = (ecad_rules::shape::track(track), ecad_rules::shape::via(via, TOP));
            assert!(is_through || !track.touches(&via), "{spokes:?}");
        }
    }
}

#[test]
fn a_spoke_passes_a_via_that_the_pad_lies_on() {
    // The area has two spokes below the walls, and between these is the via.
    let walls = [(-0.9, -0.45), (-0.9, 0.9), (0.9, 0.9), (0.9, -0.45)];
    let walls = walls.windows(2).map(|ends| sketch::track(2, 0, ends[0], ends[1]));
    let stem = sketch::track(1, 0, (0., 0.), (0., -0.6));
    let mut board = with_area(&[(0., 0.)], walls.chain([stem]).collect());
    board.vias = Arc::new(vec![sketch::via(1, (0, 3), (0., -0.6))]);
    let board = filled(board);
    assert_eq!(starved(&board, 3), 1);
    let spokes = add_spokes(&world(&board), &[PAD]);
    let [(_, tracks)] = &spokes.joined[..] else {
        panic!("{spokes:?}")
    };
    let TrackShape::Line { end, .. } = tracks[0].shape else {
        panic!()
    };
    assert!(end.y < mm(-0.9), "{end:?}");
    let after = laid(&board, &spokes);
    assert_eq!(starved(&after, 3), 0);
    let new = |kind: &Kind| !faults(&board).contains(kind);
    assert!(!faults(&after).iter().any(new));
}

#[test]
fn a_pad_reaches_its_own_via_straight_out_of_a_side_or_not_at_all() {
    let way = |via: sketch::At, tracks: Vec<Track>| {
        let mut board = with_area(&[(0., 0.)], tracks);
        board.vias = Arc::new(vec![sketch::via(1, (0, 3), via)]);
        to_own_via(&world(&filled(board)), &PAD)
    };
    let Some(Some(track)) = way((0.2, -1.3), vec![]) else {
        panic!()
    };
    let TrackShape::Line { start, end } = track.shape else {
        panic!()
    };
    assert_eq!((start, end), (at((0.2, 0.)), at((0.2, -1.3))));
    // Joined already: in the pad, or at the end of a track.
    assert_eq!(way((0., 0.3), vec![]), Some(None));
    let stem = sketch::track(1, 0, (0., 0.), (0., -1.3));
    assert_eq!(way((0., -1.3), vec![stem]), Some(None));
    let round = [((0., 0.), (1.3, 0.)), ((1.3, 0.), (1.3, -1.3))].map(|(a, b)| sketch::track(1, 0, a, b));
    assert_eq!(way((1.3, -1.3), round.to_vec()), Some(None));
    // Not its own, off to one side, or behind a track of another net.
    assert_eq!(way((0., -2.6), vec![]), None);
    assert_eq!(way((0.9, -0.9), vec![]), None);
    assert_eq!(
        way((0., -1.3), vec![sketch::track(2, 0, (-2., -0.75), (2., -0.75))]),
        None
    );
}

#[test]
fn a_spoke_leads_out_between_the_usual_turns_where_only_those_have_room() {
    // A wall all round but for a slot, a sixteenth of a turn from the sides of the pad.
    let turned = |along: f64, aside: f64| {
        let (sin, cos) = 22.5_f64.to_radians().sin_cos();
        (along * cos - aside * sin, along * sin + aside * cos)
    };
    let wall = [
        (0.9, 0.5),
        (0.0, 0.95),
        (-0.9, 0.5),
        (-0.9, -0.5),
        (0.0, -0.95),
        (0.9, -0.5),
    ];
    let wall = wall.map(|(along, aside)| turned(along, aside));
    let wall = wall.windows(2).map(|ends| sketch::track(2, 0, ends[0], ends[1]));
    let board = with_area(&[(0., 0.)], wall.collect());
    let spokes = add_spokes(&world(&board), &[PAD]);
    let after = laid(&board, &spokes);
    assert!(
        spokes.left.is_empty() && starved(&after, 1) == 0 && spokes.joined.len() == 1,
        "{spokes:?}"
    );
    assert!(faults(&after).iter().all(|kind| faults(&board).contains(kind)));
}

//! Smoothing tracks that are laid. Middles of two tracks stay 0.4 mm apart, as in `common`.

mod common;

use std::collections::HashSet;
use std::sync::Arc;

use common::sketch::{At, at, pad, part, track, zone};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::History;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::shape::{Core, Outline, Part};

/// Tracks of a net on the first layer from place to place.
fn along(net: u32, places: &[At]) -> Vec<Track> {
    places.windows(2).map(|leg| track(net, 0, leg[0], leg[1])).collect()
}

/// A pad of the net "1" at each of these places, and some tracks.
fn joined(pads: &[At], tracks: Vec<Track>) -> Board {
    Board {
        tracks: Arc::new(tracks),
        ..with_pads(pads.iter().map(|&place| pad(1, place)).collect())
    }
}

fn smooth(board: &Board) -> Smoothed {
    let all: Vec<u32> = (0..board.tracks.len() as u32).collect();
    smooth_tracks(&world(board), &all, &HashSet::new(), None).unwrap()
}

/// The board after it, which it does nothing more to and on which all is as joined as before.
fn smoothed(board: &Board) -> Board {
    let after = match smooth(board).command {
        Some(command) => command.on(board).unwrap().board,
        None => board.clone(),
    };
    assert!(smooth(&after).command.is_none(), "{:?}", lines(&after));
    let left = |board| {
        (
            Connectivity::new(board).missing(),
            Connectivity::new(board).loose_ends().len(),
        )
    };
    assert_eq!(left(&after), left(board));
    after
}

/// Where the tracks of the net "1" go, each from its lower end.
fn lines(board: &Board) -> Vec<(Point, Point)> {
    let own = board.tracks.iter().filter(|track| track.net == NetId(1)).map(ends);
    let mut lines: Vec<_> = own.map(|(a, b)| (a.min(b), a.max(b))).collect();
    lines.sort_unstable();
    lines
}

fn stays(board: &Board) {
    assert_eq!(lines(&smoothed(board)), lines(board));
}

#[test]
fn a_small_step_to_the_side_goes() {
    let kinked = [(0., 0.), (4., 0.), (4.1, 0.1), (6., 0.1), (6.1, 0.), (10., 0.)];
    let board = joined(&[(0., 0.), (10., 0.)], along(1, &kinked));
    assert_eq!(lines(&smoothed(&board)), [(at((0., 0.)), at((10., 0.)))]);
    let done = smooth(&board);
    assert_eq!((done.before.corners, done.after.corners), (4, 0));
    assert!(done.after.length < done.before.length);
}

#[test]
fn a_right_angle_becomes_45_degrees_and_the_way_shorter() {
    let board = joined(&[(0., 0.), (10., 6.)], along(1, &[(0., 0.), (10., 0.), (10., 6.)]));
    let done = smooth(&board);
    assert_eq!((done.before.sharp, done.after.sharp), (1, 0));
    assert!(done.after.length < done.before.length - 1e6);
    smoothed(&board);
}

#[test]
fn a_run_beside_the_middle_of_a_pad_moves_onto_it() {
    let beside = [(0., 0.), (0.03, 0.03), (6., 0.03), (9., 3.03)];
    let after = smoothed(&joined(&[(0., 0.), (9., 3.03)], along(1, &beside)));
    let level = lines(&after)[0];
    assert_eq!((level.0, level.1.y), (at((0., 0.)), 0), "{:?}", lines(&after));
    // The last one goes straight into the other pad.
    assert_eq!(after.tracks.len(), 3);
}

#[test]
fn it_goes_round_what_was_in_the_way() {
    let places = [(0., 0.), (3., 0.), (3., 2.), (7., 2.), (7., 0.), (10., 0.)];
    let mut tracks = along(1, &places);
    tracks.push(track(2, 0, (5., -4.), (5., 1.)));
    let after = smoothed(&joined(&[(0., 0.), (10., 0.)], tracks));
    let room = gap(&after);
    assert!(room >= mm(0.4) - 1, "{room}");
}

/// How near the middles of tracks of different nets are.
fn gap(board: &Board) -> Nm {
    let line = |track: &&Track| {
        let (a, b) = ends(track);
        Outline::new(vec![Part::new(Core::Line(a, b), 0.0)])
    };
    let (own, others): (Vec<&Track>, Vec<&Track>) = board.tracks.iter().partition(|t| t.net == NetId(1));
    let others: Vec<Outline> = others.iter().map(line).collect();
    let pairs = own.iter().map(line).flat_map(|own| {
        let near = others.iter().filter_map(|other| own.nearest(other, f64::MAX));
        near.map(|near| near.distance as Nm).collect::<Vec<_>>()
    });
    pairs.min().unwrap()
}

#[test]
fn a_branch_slides_along_its_trunk_and_stays_joined() {
    let mut tracks = along(1, &[(0., 0.), (12., 0.)]);
    tracks.extend(along(1, &[(3., 0.), (3., 4.), (9., 4.)]));
    let board = joined(&[(0., 0.), (12., 0.), (9., 4.)], tracks);
    let done = smooth(&board);
    assert!(done.after.length < done.before.length - 1e6 && done.after.sharp == 0);
    smoothed(&board);
}

#[test]
fn locked_tracks_arcs_and_kept_ones_stay() {
    let bent = along(1, &[(0., 0.), (10., 0.), (10., 6.)]);
    let mut locked = joined(&[(0., 0.), (10., 6.)], bent.clone());
    Arc::make_mut(&mut locked.tracks)
        .iter_mut()
        .for_each(|track| track.locked = true);
    stays(&locked);
    let arc = vec![track(1, 0, (0., 0.), (5., 0.)), bow((5., 0.), (7.121, 0.879), (8., 3.))];
    let arcs = joined(&[(0., 0.), (8., 3.)], arc);
    assert!(smoothed(&arcs).tracks.contains(&arcs.tracks[1]));
    let board = joined(&[(0., 0.), (10., 6.)], bent);
    let kept = smooth_tracks(&world(&board), &[0, 1], &[0, 1].into(), None).unwrap();
    assert!(kept.command.is_none());
}

#[test]
fn only_the_stretch_of_a_chosen_track_is_laid_anew() {
    let mut tracks = along(1, &[(0., 0.), (10., 0.), (10., 6.)]);
    tracks.extend(along(2, &[(0., -9.), (10., -9.), (10., -3.)]));
    let mut board = joined(&[(0., 0.), (10., 6.)], tracks);
    let others = [(0., -9.), (10., -3.)].map(|place| Arc::new(part((0., 0.), vec![pad(2, place)])));
    Arc::make_mut(&mut board.footprints).extend(others);
    let one = smooth_tracks(&world(&board), &[1], &HashSet::new(), None).unwrap();
    assert_eq!(one.changed, [0, 1]);
}

#[test]
fn bends_that_give_a_net_its_length_stay() {
    let mut places = vec![(0., 0.)];
    for n in 0..5 {
        let x = 1. + f64::from(n) * 2.;
        places.extend([(x, 0.), (x, 2.), (x + 1., 2.), (x + 1., 0.)]);
    }
    places.push((12., 0.));
    stays(&joined(&[(0., 0.), (12., 0.)], along(1, &places)));
}

#[test]
fn a_way_round_a_smaller_area_is_not_cut_short_through_it() {
    let mut board = joined(
        &[(0., 0.), (10., 0.)],
        along(1, &[(0., 0.), (0., 4.), (10., 4.), (10., 0.)]),
    );
    let area = |net, layer, (a, b): (At, At)| {
        let ring = [a, (b.0, a.1), b, (a.0, b.1)].map(at).to_vec();
        Arc::new(Zone {
            outline: vec![ring],
            ..zone(net, layer, &[(a, b)])
        })
    };
    let supply = area(2, 0, ((1., -3.), (9., 3.)));
    board.zones = Arc::new(vec![supply, area(3, 3, ((-20., -20.), (20., 20.)))]);
    let through = |board: &Board| {
        let inside = |p: Point| p.y.abs() < mm(3.) && p.x > mm(1.) && p.x < mm(9.);
        lines(board)
            .iter()
            .any(|&(a, b)| inside(Point::new((a.x + b.x) / 2, (a.y + b.y) / 2)))
    };
    assert!(!through(&smoothed(&board)));
    board.zones = Arc::default();
    assert!(through(&smoothed(&board)), "without it the straight way is free");
}

#[test]
fn tracks_on_each_other_and_a_cross_in_a_corner_stay_joined() {
    let mut tracks = along(1, &[(0., 0.), (10., 0.), (10., 6.)]);
    tracks.push(track(1, 0, (0., 0.), (10., 0.)));
    tracks.extend(along(1, &[(6., -3.), (6., 3.)]));
    smoothed(&joined(&[(0., 0.), (10., 6.), (6., -3.), (6., 3.)], tracks));
}

#[test]
fn it_is_one_step_to_undo() {
    let board = joined(&[(0., 0.), (10., 6.)], along(1, &[(0., 0.), (10., 0.), (10., 6.)]));
    let mut history = History::new(board.clone());
    history.apply(&smooth(&board).command.unwrap()).unwrap();
    assert_ne!(lines(history.board()), lines(&board));
    history.undo();
    assert_eq!(lines(history.board()), lines(&board));
}

/// The pads are 1 mm wide.
#[test]
fn a_track_bends_only_outside_its_pads() {
    let slanted = [(0., 0.), (5., 5.)];
    let bent_inside = [(0., 0.), (0.3, 0.), (3.3, 3.), (8., 3.)];
    for way in [&slanted[..], &bent_inside] {
        let pads = [way[0], way[way.len() - 1]];
        let after = smoothed(&joined(&pads, along(1, way)));
        for place in pads.map(at) {
            let own = lines(&after).into_iter().find(|(a, b)| *a == place || *b == place);
            let (a, b) = own.unwrap();
            assert!(a.x == b.x || a.y == b.y, "{:?}", lines(&after));
            assert!(a.distance(b) >= mm(0.5) as f64, "{:?}", lines(&after));
        }
    }
}

#[test]
fn a_corner_is_cut_as_wide_as_people_cut_it_where_there_is_room() {
    let longest_cut = |board: &Board| {
        let slants = lines(board)
            .into_iter()
            .filter(|(a, b)| a.x != b.x && a.y != b.y)
            .map(|(a, b)| a.distance(b));
        slants.fold(0.0, f64::max)
    };
    // The way past the corner is walled in, so that no longer slant fits.
    let around = [(-4.0, 0.0), (3.95, 0.0), (4.0, -0.05), (4.0, -8.0)];
    let ends = [around[0], around[3]];
    let mut board = joined(&ends, along(1, &around));
    let tracks = Arc::make_mut(&mut board.tracks);
    let width = tracks[0].width as f64;
    let wall = along(2, &[(-3.0, -0.8), (3.2, -0.8), (3.2, -7.0)]).into_iter();
    tracks.extend(wall.map(|track| Track { locked: true, ..track }));
    let cut = longest_cut(&smoothed(&board));
    assert!((3.0 * width..4.0 * width).contains(&cut), "{cut}");
}

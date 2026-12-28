//! What the ways of a net join, and which places are in an area.

#[path = "../../../connect/tests/common/sketch.rs"]
mod sketch;

use std::sync::Arc;

use ecad_model::{DesignSettings, LayerId, NetId, Point, Rect, mm};
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

use super::brushes::Own;
use super::chain::{Longest, Near, Necks, Since};
use super::grid::{Grid, Place};
use super::ground::Ground;
use super::known::Known;
use super::now::Now;
use super::pieces::{groups, trim};
use super::pours::{Pours, rows};
use super::prices::Prices;
use super::rounds::{Most, Try};
use super::task::{Line, Nearby, Piece};
use super::way::{Step, Way};
use super::{Laid, Watch, World, tries};

/// Two layers of 10 by 10 mm.
fn grid() -> Grid {
    let bounds = Rect::around([Point::default(), Point::new(mm(10.0), mm(10.0))]);
    Grid::new(bounds, 0, &Default::default(), vec![LayerId(0), LayerId(31)])
}

fn way(grid: &Grid, steps: &[(usize, i32, i32)]) -> Way {
    let steps = steps.iter().map(|&(layer, x, y)| grid.place(layer, x, y));
    Way(steps.map(|place| Step::new(place, false)).collect())
}

/// A net with a piece at each of some places.
fn line(places: &[Place]) -> Line {
    let piece = |&place| Piece {
        has_pad: true,
        places: vec![place],
        ..Piece::default()
    };
    Line {
        own: Own {
            net: NetId(1),
            wide: 0,
            narrow: None,
            longest: None,
            via: 0,
            small_via: None,
        },
        pieces: places.iter().map(piece).collect(),
        narrow: Vec::new(),
        passed: None,
        usual: 0,
        priority: 0,
        spread: 0,
    }
}

#[test]
fn ways_join_the_pieces_that_they_end_on_and_each_other() {
    let grid = grid();
    let at = |x, y| grid.place(0, x, y);
    let line = line(&[at(1, 1), at(4, 1), at(3, 4), at(9, 9)]);
    // The second branches off the middle of the first.
    let ways = [
        way(&grid, &[(0, 1, 1), (0, 2, 1), (0, 3, 1), (0, 4, 1)]),
        way(&grid, &[(0, 3, 1), (0, 3, 2), (0, 3, 3), (0, 3, 4)]),
    ];
    let groups = groups(&line, &ways, &Pours::default());
    let pieces: Vec<_> = groups.iter().map(|group| group.pieces.clone()).collect();
    assert_eq!(pieces, [vec![0, 1, 2], vec![3]]);
    assert_eq!(groups[0].ways, [0, 1]);
}

#[test]
fn ends_that_lead_to_nothing_are_cut_off() {
    let grid = grid();
    let line = line(&[grid.place(0, 1, 1), grid.place(0, 3, 1)]);
    let mut ways = vec![
        way(&grid, &[(0, 1, 1), (0, 2, 1), (0, 3, 1), (0, 4, 1), (0, 5, 1)]),
        // It hung on what is cut off, so it goes as well.
        way(&grid, &[(0, 5, 1), (0, 6, 1), (0, 7, 1)]),
    ];
    trim(&line, &mut ways, &Pours::default());
    assert_eq!(ways, [way(&grid, &[(0, 1, 1), (0, 2, 1), (0, 3, 1)])]);
}

#[test]
fn a_way_costs_its_length_its_turns_and_its_vias() {
    let grid = grid();
    let prices = Prices {
        via: 10.0,
        layers: vec![1.0, 2.0],
        turn: 0.5,
        narrow: 2.0,
        change: 6.0,
        near_pad: 0.0,
    };
    // Two steps, a turn and a slanted step, a via, and a step on the dearer layer.
    let way = way(
        &grid,
        &[(0, 1, 1), (0, 2, 1), (0, 3, 1), (0, 4, 2), (1, 4, 2), (1, 5, 2)],
    );
    let price = 2.0 + 0.5 + std::f32::consts::SQRT_2 + 10.0 + 2.0;
    assert!((prices.of(&way, &grid, |_| 1.0) - price).abs() < 1e-4);

    // Down through a small via, narrow for a step, and wide again.
    let at = |layer, x, y, is_narrow| Step::new(grid.place(layer, x, y), is_narrow);
    let steps = [
        at(0, 1, 1, true),
        at(1, 1, 1, true).through_small(),
        at(1, 2, 1, true),
        at(1, 2, 1, false),
    ];
    let price = (10.0 + 6.0) + 2.0 * 2.0 + 6.0;
    assert!((prices.of(&Way(steps.to_vec()), &grid, |_| 1.0) - price).abs() < 1e-4);
}

/// A net that is narrow along a row, with pads at three places of it. The last is as wide as its usual track.
fn narrow_line(grid: &Grid) -> Line {
    let at = |x| grid.place(0, x, 1);
    let mut line = line(&[at(1), at(4), at(6)]);
    line.usual = 2 * grid.step;
    line.pieces[2].pad_width = line.usual;
    line.own.longest = Some(4 * grid.step);
    let nearby = |x| Nearby {
        place: at(x),
        near: Near::Board,
        piece: None,
    };
    line.narrow = (1..=6).map(nearby).collect();
    line.note_pieces();
    line
}

#[test]
fn a_neck_goes_on_over_a_narrow_pad_and_ends_in_a_wide_one() {
    let grid = grid();
    let line = narrow_line(&grid);
    let at = |x| grid.place(0, x, 1);
    let narrow = |from: i32, to: i32| Way((from..=to).map(|x| Step::new(at(x), true)).collect());
    let mut necks = Necks::new(&line, &grid, &[narrow(1, 4), narrow(4, 6)]);
    let long = |necks: &Necks| [1, 3, 4, 6].map(|x| necks.at(&line, at(x)));
    assert_eq!(long(&necks), [5 * 12, 3 * 12, 3 * 12, 0]);
    // A wide track that leaves the first pad for long enough takes the heat there.
    necks.add(&line, &grid, &way(&grid, &[(0, 1, 1), (0, 1, 2), (0, 1, 3)]));
    assert_eq!(long(&necks), [0, 3 * 12, 3 * 12, 0]);
}

#[test]
fn a_neck_ends_only_once_the_track_has_been_wide_for_its_width() {
    let grid = grid();
    let longest = Longest::of(&narrow_line(&grid), &grid).unwrap();
    let on_board = (Near::Board, Near::Board);
    let step = |since: Since, is_narrow| longest.after(since, is_narrow, false, on_board);
    let after = |steps: &[bool]| {
        let mut steps = steps.iter();
        steps.try_fold(Since::default(), |since, &is_narrow| step(since, is_narrow))
    };
    assert_eq!(after(&[true; 4]).unwrap().narrow, 4 * 12);
    assert_eq!(after(&[true; 5]), None);
    assert_eq!(after(&[true, true, false, true, true, true]), None);
    assert_eq!(
        after(&[true, true, false, false, true, true, true]).unwrap().narrow,
        3 * 12
    );
    // Slanted steps are longer, and what lies in a pad counts for nothing.
    let slanted = longest.after(Since::default(), true, true, on_board).unwrap();
    assert_eq!(slanted.narrow, 17);
    let in_pad = longest.after(slanted, true, false, (Near::Pad, Near::Pad));
    assert_eq!(in_pad.unwrap().narrow, 17);
}

#[test]
fn an_area_has_the_places_inside_its_outline() {
    let grid = grid();
    // A U that is open to the top.
    let ring = [
        (1., 1.),
        (3., 1.),
        (3., 7.),
        (7., 7.),
        (7., 1.),
        (9., 1.),
        (9., 9.),
        (1., 9.),
    ];
    let ring = ring.map(|(x, y)| Point::new(mm(x), mm(y)));
    let mut inside = std::collections::HashSet::new();
    rows(&grid, &ring, |x, y| assert!(inside.insert((x, y))));
    let is_in = |x: f64, y: f64| {
        let window = grid.window(Rect::around([Point::new(mm(x), mm(y))]));
        inside.contains(&(window.left, window.top))
    };
    assert!(is_in(2.0, 5.0) && is_in(8.0, 5.0) && is_in(5.0, 8.0));
    assert!(!is_in(5.0, 5.0) && !is_in(0.5, 5.0) && !is_in(5.0, 9.5));
}

#[test]
fn new_tracks_that_join_nothing_are_taken_out_again() {
    let mut board = sketch::board(2, 1);
    let pads = vec![sketch::pad(1, (0.0, 0.0)), sketch::pad(1, (4.0, 0.0))];
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
    // One like it that was there before is not ours to take.
    board.tracks = Arc::new(vec![sketch::track(1, 0, (0.0, 8.0), (1.0, 8.0))]);
    let world = World::new(Arc::new(Rules::new(&board, &DesignSettings::default(), |_, _, _| {
        Strokes::default()
    })));
    let whole = sketch::track(1, 0, (0.0, 0.0), (4.0, 0.0));
    let laid = Laid {
        tracks: vec![sketch::track(1, 0, (0.0, 4.0), (1.0, 4.0)), whole],
        vias: vec![sketch::via(1, (0, 1), (1.0, 4.0))],
    };
    let now = Now::new(&world, &laid, &Watch::default()).unwrap();
    let (now, kept) = now.without_strays(&world, &laid, &Watch::default()).unwrap();
    assert_eq!((kept.tracks.as_slice(), kept.vias.len()), (&[whole][..], 0));
    assert!(now.without_strays(&world, &kept, &Watch::default()).is_none());
}

#[test]
fn a_net_with_many_pads_is_not_made_shorter_past_the_limit() {
    let mut board = sketch::board(2, 1);
    let place = |n: i32| (f64::from(n * 7 % 23), f64::from(n * 5 % 19));
    let pads = (0..40).map(|n| sketch::pad(1, place(n)));
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads.collect()))]);
    let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Strokes::default());
    let world = Arc::new(World::new(Arc::new(rules)));
    let now = Now::new(&world, &Laid::default(), &Watch::default()).unwrap();
    let layers = vec![LayerId(0), LayerId(1)];
    let ground = Ground::new(
        &world,
        &now.joined,
        &now.open(&[NetId(1)]),
        layers,
        &[],
        &Default::default(),
    );
    let (nets, _) = tries::start(&world, &ground, &Known::default(), &Watch::default(), None).unwrap();
    let work = |most| {
        let prices = Prices {
            via: 10.0,
            layers: vec![1.0; 2],
            turn: 0.3,
            narrow: 2.0,
            change: 6.0,
            near_pad: 0.0,
        };
        let mut one = Try::new(
            &ground,
            prices,
            Most {
                work: most,
                until: None,
            },
        );
        one.go_back_to(nets.clone());
        one.shorten([0].into(), &Watch::default());
        one.work()
    };
    let (all, cut) = (work(u64::MAX), work(1));
    assert!(cut * 5 < all, "{cut} of {all}");
}

#[test]
fn only_an_area_over_most_of_the_board_makes_its_layer_dear() {
    let price = |size: f64| {
        let mut board = sketch::board(2, 1);
        let pads = vec![sketch::pad(1, (0.0, 0.0)), sketch::pad(1, (40.0, 40.0))];
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
        let mut area = sketch::zone(1, 0, &[]);
        area.outline = vec![
            [(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)]
                .map(sketch::at)
                .to_vec(),
        ];
        board.zones = Arc::new(vec![Arc::new(area)]);
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Strokes::default());
        let world = Arc::new(World::new(Arc::new(rules)));
        let now = Now::new(&world, &Laid::default(), &Watch::default()).unwrap();
        let layers = vec![LayerId(0), LayerId(1)];
        let ground = Ground::new(&world, &now.joined, &[NetId(1)], layers, &[], &Default::default());
        tries::prices_of(&world, &ground, (12.0, 2.5)).layers
    };
    assert_eq!(price(10.0), [1.0, 1.0]);
    assert_eq!(price(40.0), [2.5, 1.0]);
}

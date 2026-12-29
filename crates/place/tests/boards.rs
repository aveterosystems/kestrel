//! Boards of any shape: what is in the way, what stays, and what is refused.

mod made;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ecad_edit::{Command, History, Item};
use ecad_model::*;
use ecad_place::*;
use made::*;

/// Resistors in a chain, each joined to the next.
fn chain(count: u32, size: (f64, f64)) -> Board {
    board(
        size,
        (0..count).map(|n| small(&format!("R{n}"), n + 1, n + 2)).collect(),
    )
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn square(from: (f64, f64), to: (f64, f64)) -> Rect {
    Rect::around([Point::mm(from.0, from.1), Point::mm(to.0, to.1)])
}

#[test]
fn parts_keep_to_the_board_and_off_its_holes_and_forbidden_areas() {
    let mut board = chain(12, (20.0, 20.0));
    let (hole, forbidden) = (((6.0, 6.0), (14.0, 14.0)), ((0.0, 0.0), (20.0, 5.0)));
    let mm = |(x, y): (f64, f64)| Point::mm(x, y);
    Arc::make_mut(&mut board.shapes).push(rect(mm(hole.0), mm(hole.1), EDGE));
    Arc::make_mut(&mut board.zones).push(Arc::new(keepout(forbidden.0, forbidden.1)));
    let (_, after) = placed(&board, vec![]);
    let boxes: Vec<Rect> = (0..12).map(|n| around(&after, n)).collect();
    for (n, r) in boxes.iter().enumerate() {
        let whole = square((0.0, 0.0), (20.0, 20.0));
        assert!(whole.contains(r.min) && whole.contains(r.max), "{r:?}");
        assert!(
            !overlap(r, &square(hole.0, hole.1)) && !overlap(r, &square(forbidden.0, forbidden.1)),
            "{r:?}"
        );
        assert!(boxes[..n].iter().all(|other| !overlap(r, other)), "{r:?}");
    }
}

#[test]
fn small_parts_come_out_on_the_grid_and_in_line() {
    let (_, after) = placed(&chain(8, (40.0, 40.0)), vec![]);
    let mut in_line = 0;
    for (n, f) in after.footprints.iter().enumerate() {
        assert_eq!((f.place.at.x % 100_000, f.place.at.y % 100_000), (0, 0));
        let others = after.footprints.iter().enumerate().filter(|(m, _)| *m != n);
        let is_level = |(_, o): (usize, &Arc<Footprint>)| o.place.at.x == f.place.at.x || o.place.at.y == f.place.at.y;
        in_line += usize::from(others.into_iter().any(is_level));
    }
    assert!(in_line >= 6, "{in_line} of 8");
}

#[test]
fn what_is_fixed_stays() {
    let mut board = chain(6, (30.0, 30.0));
    put(&mut board, 0, 5.0, 5.0);
    put(&mut board, 1, 25.0, 25.0);
    put(&mut board, 2, 5.0, 25.0);
    change(&mut board, 0, |f| f.locked = true);
    change(&mut board, 2, |f| f.properties[0].value = "J1".into());
    let rules = rules(&board);
    let moved = |request: Request| -> Vec<u32> {
        let layouts = place(&Request { tries: 2, ..request }, &Progress::default()).unwrap();
        layouts[0].places.iter().map(|place| place.part).collect()
    };
    let usual = || Request::new(&rules);
    assert_eq!(moved(usual()), [1, 3, 4, 5]);
    assert_eq!(
        moved(Request {
            keep_connectors: false,
            ..usual()
        }),
        [1, 2, 3, 4, 5]
    );
    assert_eq!(
        moved(Request {
            keep: vec![1, 4],
            ..usual()
        }),
        [3, 5]
    );
    assert_eq!(
        moved(Request {
            which: Which::Outside,
            ..usual()
        }),
        [3, 4, 5]
    );
    assert_eq!(
        moved(Request {
            which: Which::Parts(vec![0, 4]),
            ..usual()
        }),
        [4]
    );
    let none = Request {
        which: Which::Parts(vec![0]),
        ..usual()
    };
    assert_eq!(place(&none, &Progress::default()).unwrap_err(), Error::NothingToMove);
}

#[test]
fn a_group_goes_as_it_is() {
    let mut board = chain(5, (30.0, 30.0));
    let group = Command::Group {
        items: vec![Item::Footprint(1), Item::Footprint(3)],
    };
    board = group.on(&board).unwrap().board;
    let way = |b: &Board| {
        (
            b.footprints[3].place.at - b.footprints[1].place.at,
            b.footprints[1].place.angle,
        )
    };
    put(&mut board, 3, -140.0, -98.0);
    put(&mut board, 1, -140.0, -100.0);
    let (before, _) = way(&board);
    let (_, after) = placed(&board, vec![]);
    let (now, angle) = way(&after);
    assert_eq!(now, before.rotated(angle));
}

#[test]
fn tracks_that_stay_are_kept_clear() {
    let mut board = chain(3, (12.0, 12.0));
    // A net that no moving part is on goes right across, so the parts have to be above or below it.
    Arc::make_mut(&mut board.nets).push(Net {
        name: "other".into(),
        class: 0,
    });
    let net = NetId(board.nets.len() as u32 - 1);
    let mut fixed = small("J9", net.0, net.0);
    fixed.place.at = Point::mm(6.0, 1.0);
    Arc::make_mut(&mut board.footprints).push(Arc::new(fixed));
    Arc::make_mut(&mut board.tracks).push(Track {
        shape: TrackShape::Line {
            start: Point::mm(6.8, 1.0),
            end: Point::mm(6.8, 11.0),
        },
        width: mm(0.2),
        layer: TOP,
        net,
        locked: false,
        src: None,
    });
    let (layout, after) = placed(&board, vec![]);
    assert_eq!(layout.places.len(), 3);
    let track = square((6.7, 1.0), (6.9, 11.0));
    let touches = |f: &Arc<Footprint>| {
        f.pads
            .iter()
            .any(|pad| overlap(&Rect::around([f.place.apply(pad.at)]).grown(mm(0.2)), &track))
    };
    assert!(!after.footprints[..3].iter().any(touches));
}

/// Its tracks end at no pad while it is off the board, and lead to the only place it has.
#[test]
fn a_part_fits_again_where_its_tracks_end() {
    let connector = part("J1", (8.0, 4.0), &[(-3.0, 0.0, 1), (3.0, 0.0, 2)]);
    let mut board = board((9.0, 5.0), vec![connector]);
    let track = |x: f64, net: u32| Track {
        shape: TrackShape::Line {
            start: Point::mm(x, 0.8),
            end: Point::mm(x, 4.2),
        },
        width: MM,
        layer: TOP,
        net: NetId(net),
        locked: false,
        src: None,
    };
    board.tracks = Arc::new(vec![track(1.5, 1), track(7.5, 2)]);
    let (_, after) = placed(&board, vec![]);
    let at = |pad: usize| after.footprints[0].place.apply(after.footprints[0].pads[pad].at);
    assert!((to_mm(at(0).x) - 1.5).abs() < 0.6 && (to_mm(at(1).x) - 7.5).abs() < 0.6);
}

#[test]
fn the_projects_own_rules_count() {
    let mut board = chain(5, (30.0, 30.0));
    board.custom_rules = Some("(version 1)\n(rule apart (constraint courtyard_clearance (min 1.5mm)))".into());
    let (_, after) = placed(&board, vec![]);
    let boxes: Vec<Rect> = (0..5).map(|n| around(&after, n).grown(mm(0.749))).collect();
    for (n, r) in boxes.iter().enumerate() {
        assert!(boxes[..n].iter().all(|other| !overlap(r, other)), "{r:?}");
    }
}

#[test]
fn what_does_not_fit_says_why() {
    let error = |board: &Board| {
        let rules = rules(board);
        place(
            &Request {
                tries: 2,
                ..Request::new(&rules)
            },
            &Progress::default(),
        )
        .unwrap_err()
    };
    let Error::NoRoom { needed, there } = error(&chain(12, (6.0, 6.0))) else {
        panic!("fits")
    };
    assert!(
        (needed / 1e12 - 54.0).abs() < 1.0 && (there / 1e12 - 36.0).abs() < 0.5,
        "{needed} {there}"
    );
    let long = board((10.0, 10.0), vec![part("U1", (30.0, 1.0), &[]), small("R1", 1, 2)]);
    assert!(matches!(error(&long), Error::NoPlace { part: 0, .. }));
    let mut open = chain(2, (10.0, 10.0));
    open.shapes = Arc::default();
    assert_eq!(error(&open), Error::NoOutline);
    assert_eq!(error(&Board::default()), Error::NoOutline);
    assert_eq!(error(&board((10.0, 10.0), vec![])), Error::NothingToMove);
}

#[test]
fn the_same_seed_gives_the_same_layouts_on_any_number_of_threads() {
    let board = chain(10, (30.0, 30.0));
    let run = |threads: usize, seed: u64| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let rules = rules(&board);
        let request = Request {
            seed,
            tries: 4,
            ..Request::new(&rules)
        };
        pool.install(|| place(&request, &Progress::default()).unwrap())
    };
    let first = run(1, 7);
    assert_eq!(first, run(4, 7));
    assert_ne!(first, run(4, 8));
}

#[test]
fn layouts_differ_and_the_best_is_first() {
    let board = chain(10, (60.0, 60.0));
    let rules = rules(&board);
    let layouts = place(
        &Request {
            tries: 16,
            layouts: 3,
            ..Request::new(&rules)
        },
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(layouts.len(), 3);
    assert!(layouts.is_sorted_by(|a, b| a.measures.score <= b.measures.score));
    assert!(layouts[0].places != layouts[1].places && layouts[1].places != layouts[2].places);
    // What is said of a layout is what the board then measures.
    let after = rules.after(&layouts[0].command().on(&board).unwrap().board);
    assert_eq!(measure(&after, &[]).unwrap(), layouts[0].measures);
}

#[test]
fn a_layout_is_one_step_to_undo() {
    let board = chain(6, (30.0, 30.0));
    let (layout, after) = placed(&board, vec![]);
    let mut history = History::new(board.clone());
    history.apply(&layout.command()).unwrap();
    assert_eq!(history.board().footprints, after.footprints);
    history.undo().unwrap();
    assert_eq!(history.board().footprints, board.footprints);
    assert!(history.undo().is_none());
}

#[test]
fn each_better_layout_is_shown_as_it_is_found() {
    let board = chain(20, (50.0, 50.0));
    let rules = rules(&board);
    let shown = std::sync::Mutex::new(Vec::new());
    let show = |layout: &Layout| shown.lock().unwrap().push(layout.measures.score);
    let progress = Progress::followed(None, &|_| ()).showing(&show);
    let layouts = place(&Request::new(&rules), &progress).unwrap();
    let shown = shown.into_inner().unwrap();
    assert!(shown.windows(2).all(|two| two[1] < two[0]), "{shown:?}");
    assert_eq!(shown.last(), Some(&layouts[0].measures.score));
}

#[test]
fn it_can_be_stopped_and_heard() {
    let board = chain(60, (80.0, 80.0));
    let rules = rules(&board);
    let stopped = Progress::default();
    stopped.stop();
    let many = Request {
        tries: 5000,
        ..Request::new(&rules)
    };
    assert_eq!(place(&many, &stopped).unwrap_err(), Error::Stopped);
    let progress = Progress::default();
    std::thread::scope(|scope| {
        let work = scope.spawn(|| place(&many, &progress));
        while progress.best().is_none() {
            assert!(!work.is_finished());
            std::thread::sleep(Duration::from_millis(20));
        }
        progress.stop();
        let best = progress.best().unwrap();
        assert!((0.0..1.0).contains(&progress.fraction()) && best.measures.overlaps == 0);
        assert!(work.join().unwrap().unwrap()[0].measures.score <= best.measures.score);
    });
    let started = Instant::now();
    let limited = Request {
        time: Some(Duration::from_millis(500)),
        ..many
    };
    assert_eq!(place(&limited, &Progress::default()).unwrap()[0].measures.overlaps, 0);
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn odd_boards_give_an_answer_and_no_panic() {
    let far = Point::new(Nm::MAX / 4, Nm::MIN / 4);
    let mut boards = Vec::new();
    for how in 0..6 {
        let mut board = chain(3, (20.0, 20.0));
        match how {
            0 => change(&mut board, 0, |f| f.pads.clear()),
            1 => change(&mut board, 0, |f| (f.shapes.clear(), f.pads.clear()).1),
            2 => change(&mut board, 0, |f| f.pads[0].net = NetId(9999)),
            3 => change(&mut board, 0, |f| f.pads[0].size = (0, -5)),
            4 => change(&mut board, 0, |f| f.place.at = far),
            _ => change(&mut board, 0, |f| f.place.angle = f64::NAN),
        }
        boards.push(board);
    }
    let mut no_layers = chain(3, (20.0, 20.0));
    Arc::make_mut(&mut no_layers.layers).truncate(1);
    boards.push(no_layers);
    let mut flat = chain(3, (20.0, 0.0));
    flat.nets = Arc::default();
    boards.push(flat);
    for (n, board) in boards.iter().enumerate() {
        let rules = rules(board);
        let result = place(
            &Request {
                tries: 2,
                ..Request::new(&rules)
            },
            &Progress::default(),
        );
        let is_sound = |layout: &Layout| layout.measures.overlaps == 0 && layout.measures.score.is_finite();
        assert!(result.is_err() || result.unwrap().iter().all(is_sound), "{n}");
    }
}

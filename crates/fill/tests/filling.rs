//! Following a fill, stopping it, and filling again after an edit.

mod small_board;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ecad_fill::{Control, fill, refill};
use ecad_model::*;
use ecad_rules::ItemId;
use small_board::*;

/// Nine areas side by side with a plane under them, and tracks of another net across.
fn busy() -> SmallBoard {
    let mut small = SmallBoard::new();
    small.add_area(area(1, 0, square((1.0, 1.0), (19.0, 19.0))));
    for n in 0..9 {
        let (x, y) = (2.0 + (n % 3) as f64 * 5.0, 2.0 + (n / 3) as f64 * 5.0);
        small.add_area(area(2, n + 1, square((x, y), (x + 4.0, y + 4.0))));
        small.add_pads(vec![pad(2, Point::mm(x + 1.0, y + 1.0), 0.6)]);
    }
    small.add_track(3, (3.0, 5.0), (18.0, 5.0));
    small.add_track(3, (3.0, 14.0), (18.0, 14.0));
    small
}

fn all_fills(small: &SmallBoard, filled: &ecad_fill::Filled) -> Vec<Vec<ZoneFill>> {
    (0..small.board.zones.len())
        .map(|n| filled.fills(ItemId::Zone(n as u32)))
        .collect()
}

#[test]
fn progress_counts_every_area_and_a_stop_ends_it() {
    let small = busy();
    let (most, calls) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let progress = |done: usize, all: usize| {
        // Each of the ten parts is poured, and then gives way.
        assert_eq!(all, 20);
        most.fetch_max(done, Ordering::Relaxed);
        calls.fetch_add(1, Ordering::Relaxed);
    };
    let stop = AtomicBool::new(false);
    let control = Control {
        stop: Some(&stop),
        progress: Some(&progress),
    };
    assert!(fill(small.rules(), &control).is_some());
    assert_eq!((most.into_inner(), calls.into_inner()), (20, 20));

    let halt = |_: usize, _: usize| stop.store(true, Ordering::Relaxed);
    let control = Control {
        stop: Some(&stop),
        progress: Some(&halt),
    };
    assert!(fill(small.rules(), &control).is_none());
}

#[test]
fn filling_twice_gives_the_same_copper() {
    let small = busy();
    assert_eq!(all_fills(&small, &small.fill()), all_fills(&small, &small.fill()));
}

/// Fills again after an edit, and checks it against a fill from nothing.
fn check(small: &SmallBoard, edit: impl FnOnce(&mut SmallBoard)) {
    let before = small.fill();
    let mut edited = small.clone();
    edit(&mut edited);
    let again = refill(&before, &edited.board, &Control::default());
    let again = all_fills(&edited, &again.unwrap());
    assert_eq!(again, all_fills(&edited, &edited.fill()));
    assert_ne!(again, all_fills(small, &before));
}

#[test]
fn filling_again_after_an_edit_is_as_good_as_starting_over() {
    let small = busy();
    check(&small, |s| {
        let track = &mut Arc::make_mut(&mut s.board.tracks)[0];
        track.shape = TrackShape::Line {
            start: Point::mm(3.0, 10.0),
            end: Point::mm(18.0, 10.0),
        };
    });
    // A pad that goes leaves its area an island, and the plane then takes its place.
    check(&small, |s| {
        Arc::make_mut(&mut s.board.footprints).remove(0);
    });
    check(&small, |s| {
        Arc::make_mut(&mut Arc::make_mut(&mut s.board.zones)[5]).outline = vec![square((8.0, 8.0), (10.0, 10.0))];
    });
    check(&small, |s| {
        Arc::make_mut(&mut s.board.zones).pop();
    });
    check(&small, |s| {
        s.add_area(area(3, 20, square((9.0, 9.0), (12.0, 12.0))));
    });
    // The edge of the board and its limits count everywhere.
    check(&small, |s| {
        Arc::make_mut(&mut s.board.shapes)[0].kind = ShapeKind::Circle {
            centre: Point::mm(10.0, 10.0),
            radius: 9 * MM,
        };
    });
    check(&small, |s| Arc::make_mut(&mut s.board.limits).clearance = Some(MM));
}

#[test]
fn filling_again_follows_what_a_pad_or_via_is_on_one_layer() {
    let mut small = busy();
    small.add_via(3, Point::mm(4.0, 10.0));
    let on_top = LayerSet::from_iter([TOP]);
    check(&small, |s| {
        Arc::make_mut(&mut s.board.vias)[0].others = vec![(on_top, 2 * MM)]
    });
    check(&small, |s| {
        Arc::make_mut(&mut s.board.vias)[0].machining = drilled_out(3 * MM)
    });
    check(&small, |s| {
        let part = Arc::make_mut(&mut Arc::make_mut(&mut s.board.footprints)[4]);
        part.pads[0].others = vec![PadLook {
            layers: on_top,
            shape: PadShape::Rect,
            size: (2 * MM, MM),
            offset: Point::mm(0.5, 0.0),
        }];
    });
}

#[test]
fn copper_goes_into_the_board() {
    let mut small = busy();
    let filled = small.fill();
    assert_eq!(filled.areas().len(), 10);
    filled.put_into(&mut small.board, &filled.areas());
    for (n, zone) in small.board.zones.iter().enumerate() {
        assert!(!zone.fills.is_empty());
        assert_eq!(zone.fills, filled.fills(ItemId::Zone(n as u32)));
    }
}

#[test]
fn only_areas_that_an_edit_touches_get_other_copper() {
    let mut small = busy();
    // As if another program had filled it, a little differently.
    let theirs = |board: &Board, n: usize| {
        vec![ZoneFill {
            layer: TOP,
            outline: board.zones[n].outline[0].clone(),
            island: false,
        }]
    };
    for n in 0..small.board.zones.len() {
        let fills = theirs(&small.board, n);
        Arc::make_mut(&mut Arc::make_mut(&mut small.board.zones)[n]).fills = fills;
    }
    let before = small.fill();
    // Across the first of the small areas, and so across the plane that it lies in.
    small.add_track(3, (3.0, 2.0), (3.0, 4.0));
    let filled = refill(&before, &small.board, &Control::default()).unwrap();
    let needed = filled.needed(&before, before.board(), &small.board);
    assert_eq!(needed, [ItemId::Zone(0), ItemId::Zone(1)]);
    filled.put_into(&mut small.board, &needed);
    assert_eq!(small.board.zones[1].fills, filled.fills(ItemId::Zone(1)));
    assert_eq!(small.board.zones[2].fills, theirs(&small.board, 2));
    // Copper that is not from before the edit is no good, even where the edit did not reach.
    let zone = Arc::make_mut(&mut Arc::make_mut(&mut small.board.zones)[2]);
    zone.fills.clear();
    assert!(
        filled
            .needed(&before, before.board(), &small.board)
            .contains(&ItemId::Zone(2))
    );
}

#[test]
fn old_copper_that_reaches_too_far_is_filled_with_what_is_beside_it() {
    let mut small = SmallBoard::new();
    for (net, x) in [(1, 1.0), (2, 6.0), (3, 11.0), (1, 17.0)] {
        small.add_area(area(net, 0, square((x, 1.0), (x + 4.9, 6.0))));
    }
    let filled = small.fill();
    let all = filled.areas();
    filled.put_into(&mut small.board, &all);
    assert!(filled.strays(&small.board).is_empty());
    // As a file could have them that was filled by other rules: the third up to its outline, the last with less.
    let zones = Arc::make_mut(&mut small.board.zones);
    let third = Arc::make_mut(&mut zones[2]);
    third.fills[0].outline = third.outline[0].clone();
    Arc::make_mut(&mut zones[3]).fills[0].outline = square((18.0, 2.0), (19.0, 3.0));
    let strays = filled.strays(&small.board);
    assert_eq!(strays.iter().copied().collect::<Vec<_>>(), [ItemId::Zone(2)]);
    let [first, second, third] = [0, 1, 2].map(ItemId::Zone);
    assert_eq!(filled.with_strays(vec![first], &strays), [first]);
    assert_eq!(filled.with_strays(vec![second], &strays), [second, third]);
}

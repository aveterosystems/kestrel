//! Following a fill, stopping it, and filling again after an edit.

mod small_board;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ecad_fill::{AreaId, Changed, Control, Pour, fill, refill};
use ecad_model::*;
use small_board::*;

/// Nine areas side by side with a plane under them, and tracks of another net across.
fn busy() -> SmallBoard {
    let mut small = SmallBoard::new();
    small.add_area(area(1, 0, square((1.0, 1.0), (19.0, 19.0))), Pour::default());
    for n in 0..9 {
        let (x, y) = (2.0 + (n % 3) as f64 * 5.0, 2.0 + (n / 3) as f64 * 5.0);
        small.add_area(area(2, n + 1, square((x, y), (x + 4.0, y + 4.0))), Pour::default());
        small.add_pads(vec![pad(2, Point::mm(x + 1.0, y + 1.0), 0.6)]);
    }
    small.add_track(3, (3.0, 5.0), (18.0, 5.0));
    small.add_track(3, (3.0, 14.0), (18.0, 14.0));
    small
}

fn all_fills(small: &SmallBoard, filled: &ecad_fill::Filled) -> Vec<Vec<ZoneFill>> {
    (0..small.board.zones.len())
        .map(|n| filled.fills(AreaId::on_board(n)))
        .collect()
}

#[test]
fn progress_counts_every_area_and_a_stop_ends_it() {
    let small = busy();
    let (most, calls) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let progress = |done: usize, all: usize| {
        assert_eq!(all, 10);
        most.fetch_max(done, Ordering::Relaxed);
        calls.fetch_add(1, Ordering::Relaxed);
    };
    let stop = AtomicBool::new(false);
    let control = Control {
        stop: Some(&stop),
        progress: Some(&progress),
    };
    assert!(small.job(|job| fill(job, &control)).is_some());
    assert_eq!((most.into_inner(), calls.into_inner()), (10, 10));

    let halt = |_: usize, _: usize| stop.store(true, Ordering::Relaxed);
    let control = Control {
        stop: Some(&stop),
        progress: Some(&halt),
    };
    assert!(small.job(|job| fill(job, &control)).is_none());
}

#[test]
fn filling_twice_gives_the_same_copper() {
    let small = busy();
    assert_eq!(all_fills(&small, &small.fill()), all_fills(&small, &small.fill()));
}

/// Fills again after an edit, and checks it against a fill from nothing.
fn check(small: &SmallBoard, changed: &[Changed], edit: impl FnOnce(&mut SmallBoard)) {
    let before = small.fill();
    let mut edited = small.clone();
    edit(&mut edited);
    let again = edited.job(|job| refill(job, &before, changed, &Control::default()));
    let again = all_fills(&edited, &again.unwrap());
    assert_eq!(again, all_fills(&edited, &edited.fill()));
    assert_ne!(again, all_fills(small, &before));
}

#[test]
fn filling_again_after_an_edit_is_as_good_as_starting_over() {
    let small = busy();
    let around = |a: (f64, f64), b: (f64, f64)| Changed {
        bounds: Rect::around([Point::mm(a.0, a.1), Point::mm(b.0, b.1)]),
        layers: LayerSet(u128::MAX),
    };
    let places = [around((2.9, 4.9), (18.1, 5.1)), around((2.9, 9.9), (18.1, 10.1))];
    check(&small, &places, |s| {
        let track = &mut Arc::make_mut(&mut s.board.tracks)[0];
        track.shape = TrackShape::Line {
            start: Point::mm(3.0, 10.0),
            end: Point::mm(18.0, 10.0),
        };
    });
    // A pad that goes leaves its area an island, and the plane then takes its place.
    check(&small, &[around((2.7, 2.7), (3.3, 3.3))], |s| {
        Arc::make_mut(&mut s.board.footprints).remove(0);
    });
    // Changes of areas are found without being told.
    check(&small, &[], |s| {
        Arc::make_mut(&mut Arc::make_mut(&mut s.board.zones)[5]).outline = vec![square((8.0, 8.0), (10.0, 10.0))];
    });
    check(&small, &[], |s| {
        Arc::make_mut(&mut s.board.zones).pop();
    });
    check(&small, &[], |s| {
        s.add_area(area(3, 20, square((9.0, 9.0), (12.0, 12.0))), Pour::default());
    });
}

#[test]
fn copper_goes_into_the_board() {
    let mut small = busy();
    let filled = small.fill();
    filled.put_into(&mut small.board);
    for (n, zone) in small.board.zones.iter().enumerate() {
        assert!(!zone.fills.is_empty());
        assert_eq!(zone.fills, filled.fills(AreaId::on_board(n)));
    }
}

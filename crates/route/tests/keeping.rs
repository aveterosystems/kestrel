//! What everything on a layer asks of a track, as it is shown before the track gets there.

mod common;

use common::sketch::{at, pad, part, track, via, zone};
use common::*;
use ecad_edit::Item;
use ecad_model::*;
use ecad_route::{Corners, *};
use ecad_rules::{ItemId, shape};

fn asking(nets: &[u32], layer: LayerId) -> Asking {
    Asking {
        nets: nets.iter().copied().map(NetId).collect(),
        width: mm(0.2),
        layer,
    }
}

fn kept(board: &Board, asking: &Asking) -> Vec<Kept> {
    kept_clear(&world(board), asking, &[], &Laid::default())
}

/// The gap that is asked for round the thing at a place.
fn gap_at(kept: &[Kept], place: (f64, f64)) -> Option<Nm> {
    kept.iter()
        .filter(|k| k.outline.contains(at(place)))
        .map(|k| k.gap)
        .max()
}

/// Two classes, of which that of the net "3" asks for more, and something of every kind.
fn mixed() -> Board {
    let mut board = with_edge();
    let mut classes = (*board.classes).clone();
    classes.push(NetClass {
        name: "Wide".into(),
        clearance: Some(mm(0.4)),
        ..NetClass::default()
    });
    board.classes = classes.into();
    let nets = std::sync::Arc::make_mut(&mut board.nets);
    nets[3].class = 1;
    let own = part((0.0, 0.0), vec![pad(1, (0.0, 0.0))]);
    let other = part((0.0, 0.0), vec![pad(2, (3.0, 0.0))]);
    let mut poured = zone(2, 0, &[]);
    poured.outline = vec![
        [(-4.0, -4.0), (-2.0, -4.0), (-2.0, -3.0), (-4.0, -3.0)]
            .map(at)
            .to_vec(),
    ];
    poured.keepout = Some(Keepout {
        tracks: true,
        ..Keepout::default()
    });
    Board {
        tracks: vec![
            track(1, 0, (0.0, 0.0), (0.0, 1.0)),
            track(3, 0, (-3.0, -1.0), (-3.0, 2.0)),
            track(2, 3, (1.0, 3.0), (2.0, 3.0)),
        ]
        .into(),
        vias: vec![via(2, (0, 3), (2.0, 3.0))].into(),
        footprints: vec![own.into(), other.into()].into(),
        zones: vec![poured.into()].into(),
        ..board
    }
}

#[test]
fn each_thing_asks_for_what_the_rules_say() {
    let top = kept(&mixed(), &asking(&[1], TOP));
    assert_eq!(gap_at(&top, (0.0, 0.5)), None, "a net keeps nothing from itself");
    assert_eq!(gap_at(&top, (3.0, 0.0)), Some(mm(0.2)));
    assert_eq!(gap_at(&top, (-3.0, 0.0)), Some(mm(0.4)), "the stronger class counts");
    assert_eq!(gap_at(&top, (5.0, 1.0)), Some(mm(0.5)), "the edge of the board");
    assert_eq!(gap_at(&top, (-3.0, -3.5)), Some(0), "a keep-out is only its own area");
    assert_eq!(
        gap_at(&top, (1.2, 3.0)),
        None,
        "what is on another layer isn't in the way"
    );
    let bottom = kept(&mixed(), &asking(&[1], BOTTOM));
    assert_eq!(gap_at(&bottom, (1.2, 3.0)), Some(mm(0.2)));
    assert_eq!(gap_at(&bottom, (3.0, 0.0)), None);
    for both in [&top, &bottom] {
        assert_eq!(gap_at(both, (2.25, 3.0)), Some(mm(0.2)), "the ring of a via");
        assert_eq!(
            gap_at(both, (2.0, 3.0)),
            Some(mm(0.25)),
            "its hole, which asks for more"
        );
    }
}

#[test]
fn nets_that_are_laid_together_ask_nothing_of_each_other() {
    let pair = kept(&mixed(), &asking(&[1, 2], TOP));
    assert_eq!(gap_at(&pair, (3.0, 0.0)), None);
    assert_eq!(gap_at(&pair, (-3.0, 0.0)), Some(mm(0.4)));
}

#[test]
fn what_is_pushed_aside_asks_where_it_goes() {
    let pushed = Laid {
        tracks: vec![
            track(3, 0, (-4.0, -1.0), (-4.0, 2.0)),
            track(3, 3, (0.0, 4.0), (1.0, 4.0)),
        ],
        vias: vec![],
    };
    let kept = kept_clear(&world(&mixed()), &asking(&[1], TOP), &[Item::Track(1)], &pushed);
    assert_eq!(gap_at(&kept, (-3.0, 0.0)), None);
    assert_eq!(gap_at(&kept, (-4.0, 0.0)), Some(mm(0.4)));
    assert_eq!(gap_at(&kept, (0.5, 4.0)), None, "on another layer");
}

/// A straight track in any direction is told to be too close exactly where it runs into what is shown.
#[test]
fn the_router_agrees_with_what_is_shown() {
    let board = mixed();
    let kept = kept(&board, &asking(&[1], TOP));
    let options = Options {
        mode: Mode::Mark,
        corners: Corners::Free,
        ..Options::on(TOP)
    };
    let mut route = start_with(&board, (0.0, 0.0), options);
    let (mut clear, mut close) = (0, 0);
    for step in 0..720 {
        let angle = f64::from(step) * std::f64::consts::TAU / 720.0;
        for far in [1.5, 2.37, 3.3, 4.31] {
            let preview = route.move_to(at((far * angle.cos(), far * angle.sin())));
            let too_close = preview.head.tracks.iter().any(|laid| {
                let own = shape::track(laid);
                // Whole nanometres can't say exactly where a slanted track is.
                kept.iter()
                    .any(|k| own.nearest(&k.outline, (k.gap - 1).max(1) as f64).is_some())
            });
            assert_eq!(
                !preview.clashes.is_empty(),
                too_close,
                "{step} {far}: {:?}",
                preview.clashes
            );
            *(if too_close { &mut close } else { &mut clear }) += 1;
        }
    }
    assert!(clear > 500 && close > 500, "{clear} clear, {close} too close");
}

/// What the thing is that holds a track of the net "1" with its end at `end`, and the gap to it.
fn held(tracks: &[Track], end: (f64, f64)) -> Option<(ItemId, Nm, bool)> {
    let kept = kept(&mixed(), &asking(&[1], TOP));
    let hold = held_by(&kept, tracks, at(end))?;
    assert!(
        (hold.from.distance(hold.to) - hold.found as f64).abs() < 3.0,
        "the gap is drawn as long as it is"
    );
    Some((hold.kept.item?, hold.found, hold.is_too_close()))
}

#[test]
fn a_track_is_held_by_what_it_lies_against() {
    // The track of net "3" is 0.2 wide at x -3, and asks for 0.4.
    let beside = |gap: f64| track(1, 0, (-2.8 + gap, 0.0), (-2.8 + gap, 1.0));
    let end = (0.0, 0.0);
    assert_eq!(held(&[beside(0.4)], end), Some((ItemId::Track(1), mm(0.4), false)));
    assert_eq!(held(&[beside(0.5)], end), None, "there is room left");
    assert_eq!(held(&[beside(0.3)], end), Some((ItemId::Track(1), mm(0.3), true)));
}

#[test]
fn of_several_the_worst_and_then_the_nearest_to_the_end_holds_it() {
    // One against the edge of the board, at y 5, and one against the track of net "3".
    let edge = track(1, 0, (0.0, 4.4), (1.0, 4.4));
    let other = track(1, 0, (-2.4, 0.0), (-2.4, 1.0));
    let is_edge = |end| !matches!(held(&[edge, other], end).unwrap().0, ItemId::Track(_));
    assert!(is_edge((1.0, 4.4)));
    assert!(!is_edge((-2.4, 0.0)));
    let too_close = track(1, 0, (-2.6, 0.0), (-2.6, 1.0));
    assert!(held(&[edge, too_close], (1.0, 4.4)).unwrap().2);
}

/// The router leaves more room than it has to where there is some, and only then does nothing hold the track.
#[test]
fn a_track_that_can_go_no_nearer_is_held() {
    let mut board = with_edge();
    board.vias = vec![via(2, (0, 3), (0.0, 0.0))].into();
    let kept = kept(&board, &asking(&[1], TOP));
    let mut route = start_with(&board, (4.0, 0.0), Options::on(TOP));
    let mut held = |x: f64| {
        let preview = route.move_to(at((x, 0.0)));
        assert!(preview.clashes.is_empty(), "{:?}", preview.clashes);
        let hold = held_by(&kept, &preview.head.tracks, preview.end)?;
        Some((hold.kept.item?, hold.is_too_close()))
    };
    assert_eq!(held(2.0), None, "it hasn't come to the via");
    assert_eq!(held(0.1), Some((ItemId::Via(0), false)), "the pointer is on the via");
    assert_eq!(held(-2.0), None, "it went past with room to spare");
}

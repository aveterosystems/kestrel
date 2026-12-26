//! Tuning lengths: one track, a pair together and the skew of a pair, to a length or a time, measured on the board
//! as the checks measure it.

mod common;

use std::sync::Arc;

use common::sketch::{At, at, track};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

/// The nets "1" and "2", renamed as the two halves of a pair.
fn paired(mut board: Board) -> Board {
    let nets = Arc::make_mut(&mut board.nets);
    nets[1].name = "D_P".into();
    nets[2].name = "D_N".into();
    board
}

fn rules(board: &Board, custom: &str) -> Arc<Rules> {
    let settings = DesignSettings {
        custom_rules: Some(format!("(version 1) {custom}").into()),
        ..DesignSettings::default()
    };
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    Arc::new(Rules::new(board, &settings, none))
}

fn measure(board: &Board, rules: &Rules, net: NetId) -> Measure {
    let connected = Connectivity::new(board);
    let delay = |t: &Track| rules.track_delay(net, t.layer, t.width);
    Measure {
        length: connected.length_of(net).total(),
        delay: connected.delay_of(net, delay, 0.0),
    }
}

/// Tunes from `from` with the pointer at `to`, and gives the board afterwards with what was shown.
fn tune(board: &Board, custom: &str, what: Tuned, from: At, to: At) -> (Board, Tuning, Command) {
    let rules = rules(board, custom);
    let world = Arc::new(World::new(rules.clone()));
    let options = TuneOptions {
        reach: mm(0.3),
        ..TuneOptions::of(what)
    };
    let mut tune = Tune::start(world, at(from), options, &|net| measure(board, &rules, net)).unwrap();
    let tuning = tune.move_to(at(to)).clone();
    let command = tune.command().expect("bends");
    let after = command.on(board).unwrap().board;
    (after, tuning, command)
}

fn length(board: &Board, net: u32) -> f64 {
    Connectivity::new(board).length_of(NetId(net)).total() as f64
}

/// The nearest that two tracks of different nets come, from edge to edge.
fn nearest_between(board: &Board, a: u32, b: u32) -> f64 {
    let of = |net| board.tracks.iter().filter(move |t| t.net == NetId(net));
    let mut nearest = f64::INFINITY;
    for one in of(a) {
        for other in of(b) {
            let (p, q) = (ends(one), ends(other));
            let gap = segment_gap(p, q) - (one.width + other.width) as f64 / 2.0;
            nearest = nearest.min(gap);
        }
    }
    nearest
}

fn segment_gap(a: (Point, Point), b: (Point, Point)) -> f64 {
    let to_segment = |p: Point, (s, e): (Point, Point)| {
        let (dx, dy) = ((e.x - s.x) as f64, (e.y - s.y) as f64);
        let t = (((p.x - s.x) as f64 * dx + (p.y - s.y) as f64 * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
        (s.x as f64 + t * dx - p.x as f64).hypot(s.y as f64 + t * dy - p.y as f64)
    };
    [
        to_segment(a.0, b),
        to_segment(a.1, b),
        to_segment(b.0, a),
        to_segment(b.1, a),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

const FORTY: &str = "(rule long (constraint length (min 39.9mm) (opt 40mm) (max 40.1mm)))";

#[test]
fn one_track_gets_exactly_the_length_its_rule_prefers() {
    let board = with_tracks(vec![track(1, 0, (0.0, 0.0), (30.0, 0.0))]);
    let (after, tuning, command) = tune(&board, FORTY, Tuned::Length, (5.0, 0.0), (25.0, 2.0));
    assert!((length(&after, 1) - 40e6).abs() < 3.0, "{}", length(&after, 1));
    assert!(tuning.gauge.is_met() && tuning.count > 0);
    // Bends stay on the side of the pointer, no higher than it is.
    assert!(after.tracks.iter().all(|t| (0..=mm(2.0)).contains(&ends(t).0.y)));
    let Command::Tune { pattern, .. } = command else {
        panic!("a tuning");
    };
    assert!(pattern.contains("(tuning_mode \"single\")") && pattern.contains("(target_length 40)"));
    let group = after.groups.last().expect("a group");
    assert_eq!(group.members.len(), after.tracks.len());
    assert!(group.generated.is_some());
}

#[test]
fn a_target_out_of_reach_gets_all_that_fits_and_says_what_is_left() {
    let board = with_tracks(vec![track(1, 0, (0.0, 0.0), (30.0, 0.0))]);
    let far = "(rule long (constraint length (opt 200mm)))";
    let (after, tuning, _) = tune(&board, far, Tuned::Length, (5.0, 0.0), (25.0, 2.0));
    let left = tuning.gauge.left().unwrap();
    assert!(!tuning.gauge.is_met() && left > 100e6);
    assert!((length(&after, 1) + left - 200e6).abs() < 3.0);
}

#[test]
fn bends_go_lower_to_keep_clear_of_other_nets() {
    let board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (30.0, 0.0)),
        track(3, 0, (0.0, 1.5), (30.0, 1.5)),
    ]);
    let (after, tuning, _) = tune(&board, FORTY, Tuned::Length, (5.0, 0.0), (25.0, 3.0));
    assert!(tuning.clashes.is_empty());
    assert!(
        nearest_between(&after, 1, 3) >= 0.2e6 - 2.0,
        "{}",
        nearest_between(&after, 1, 3)
    );
    // Each corner is rounded to a whole nanometre.
    assert!((length(&after, 1) - 40e6).abs() < 10.0, "{}", length(&after, 1));
}

#[test]
fn both_tracks_of_a_pair_gain_the_same_and_keep_their_gap() {
    let board = paired(with_tracks(vec![
        track(1, 0, (0.0, 0.0), (30.0, 0.0)),
        track(2, 0, (0.0, 0.4), (30.0, 0.4)),
    ]));
    let (after, tuning, _) = tune(&board, FORTY, Tuned::Pair, (5.0, 0.0), (25.0, -3.0));
    let (p, n) = (length(&after, 1), length(&after, 2));
    assert!((p - n).abs() < 4.0, "{p} {n}");
    assert!(((p + n) / 2.0 - 40e6).abs() < 3.0);
    assert!(tuning.gauge.is_met());
    // Their edges stay the gap apart, 0.2 mm, and come no nearer.
    assert!((nearest_between(&after, 1, 2) - 0.2e6).abs() < 3.0);
}

#[test]
fn a_diagonal_pair_clicked_on_its_negative_half_bends_both_halves_on_either_side() {
    // Both halves at 45 degrees, 0.4 mm apart between middles, as a pair is often laid.
    let side = 0.4 / 2f64.sqrt();
    let board = paired(with_tracks(vec![
        track(1, 0, (0.0, 0.0), (20.0, 20.0)),
        track(2, 0, (-side, side), (20.0 - side, 20.0 + side)),
    ]));
    let before = length(&board, 1);
    for pointer in [(17.0, 14.0), (14.0, 17.0)] {
        let (after, tuning, _) = tune(&board, FORTY, Tuned::Pair, (5.0 - side, 5.0 + side), pointer);
        let (p, n) = (length(&after, 1), length(&after, 2));
        assert!(
            tuning.count > 0 && p > before + 1e6,
            "{pointer:?}: {} bends, {p}",
            tuning.count
        );
        assert!((p - n).abs() < 4.0, "{p} {n}");
        assert!((nearest_between(&after, 1, 2) - 0.2e6).abs() < 3.0);
    }
}

#[test]
fn the_shorter_half_bends_away_from_the_other_to_match_it() {
    let board = paired(with_tracks(vec![
        track(1, 0, (0.0, 0.0), (30.0, 0.0)),
        track(2, 0, (0.0, 0.4), (28.0, 0.4)),
    ]));
    let (after, tuning, _) = tune(&board, "", Tuned::Skew, (5.0, 0.4), (25.0, -2.0));
    assert!((length(&after, 2) - length(&after, 1)).abs() < 3.0);
    assert!(tuning.gauge.is_met());
    let n = after.tracks.iter().filter(|t| t.net == NetId(2));
    assert!(n.into_iter().all(|t| ends(t).0.y >= mm(0.4) && ends(t).1.y >= mm(0.4)));
}

#[test]
fn a_limit_in_time_is_reached_by_the_delay_of_the_layer() {
    let board = with_tracks(vec![track(1, 0, (0.0, 0.0), (30.0, 0.0))]);
    let time = "(rule slow (constraint length (min 299ps) (opt 300ps) (max 301ps)))";
    let (after, tuning, command) = tune(&board, time, Tuned::Length, (5.0, 0.0), (25.0, 2.0));
    let rules = rules(&after, time);
    let picoseconds = measure(&after, &rules, NetId(1)).delay / 1e6;
    assert!((picoseconds - 300.0).abs() < 0.001, "{picoseconds}");
    assert!(tuning.gauge.in_time && tuning.gauge.is_met());
    let Command::Tune { pattern, .. } = command else {
        panic!()
    };
    assert!(pattern.contains("(target_delay 300)"));
}

#[test]
fn nothing_to_tune_is_said_plainly() {
    let board = with_tracks(vec![track(1, 0, (0.0, 0.0), (30.0, 0.0))]);
    let rules = rules(&board, "");
    let world = Arc::new(World::new(rules.clone()));
    let start = |at_: At, what| {
        let options = TuneOptions {
            reach: mm(0.3),
            ..TuneOptions::of(what)
        };
        Tune::start(world.clone(), at(at_), options, &|_| Measure::default()).err()
    };
    assert_eq!(start((5.0, 5.0), Tuned::Length), Some(NoTune::NotATrack));
    assert_eq!(start((5.0, 0.0), Tuned::Pair), Some(NoTune::NoPair));
}

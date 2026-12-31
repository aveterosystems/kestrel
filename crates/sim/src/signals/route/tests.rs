//! Small boards whose lines can be counted by hand.

use std::sync::atomic::AtomicBool;

use ecad_model::{Board, LayerId, PadShape, Point, StackKind, ViaKind, mm};

use super::*;
use crate::Control;
use crate::impedance::{Follower, LIGHT};
use crate::signals::Edge;
use crate::small_boards::{A, F, GND, add, board, copper, part, slab, smd, track, via};

fn laminated(layers: usize, gap: f64) -> Board {
    let mut b = board(layers, 35.0, gap);
    let stackup = std::sync::Arc::make_mut(&mut b.stackup).iter_mut();
    stackup
        .filter(|l| l.kind == StackKind::Core)
        .for_each(|l| l.permittivity = Some(4.2));
    b
}

/// Two layers with ground over all of the lower one, and a part with one pad of `A` at each point.
pub(super) fn with_pads(at: &[[f64; 2]]) -> Board {
    let mut b = laminated(2, 0.2);
    copper(&mut b, GND, LayerId(1), vec![slab(-20.0, -20.0, 60.0, 20.0)]);
    for (i, [x, y]) in at.iter().enumerate() {
        let pad = smd("1", Point::ZERO, PadShape::Rect, 0.4, 0.4, A, F);
        add(&mut b, part(&format!("U{i}"), Point::mm(*x, *y), vec![pad]));
    }
    b
}

pub(super) fn line(b: &mut Board, layer: LayerId, points: &[[f64; 2]]) {
    for ends in points.windows(2) {
        let [from, to] = [ends[0], ends[1]].map(|[x, y]| Point::mm(x, y));
        track(b, A, layer, 0.3, from, to);
    }
}

pub(super) fn route(b: &Board) -> Result<Route, NoRoute> {
    let stack = Stackup::new(b).unwrap();
    let along = Follower::new(stack.clone())
        .along_net(b, A, None, &Control::default())
        .unwrap();
    Route::new(b, &stack, A, &along)
}

pub(super) fn wiring(rise: f64) -> Wiring {
    Wiring {
        driver: 0,
        ohms: 25.0,
        edge: Edge::from_10_to_90(rise),
        loads: vec![],
        buffers: None,
    }
}

fn play(route: &Route) -> Result<Played, NoRoute> {
    route.play(&wiring(300e-12), &AtomicBool::new(false))
}

/// Millimetres of track in each line, the shortest first.
fn lengths(route: &Route) -> Vec<f64> {
    let long = |line: &Line| line.stretches.iter().map(Stretch::length).sum::<f64>() / 1e6;
    let mut out: Vec<f64> = route.lines.iter().map(long).collect();
    out.sort_by(f64::total_cmp);
    out
}

fn assert_lengths(route: &Route, wanted: &[f64]) {
    let found = lengths(route);
    let is_near = found.len() == wanted.len() && found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.01);
    assert!(is_near, "{found:?} instead of {wanted:?}");
}

#[test]
fn a_track_in_many_short_steps_is_one_line_of_its_whole_length() {
    let mut b = with_pads(&[[0.0, 0.0], [20.0, 0.0]]);
    // Steps shorter than the track is wide, with a right angle: no corner may be cut.
    let along = (0..=100).map(|i| [f64::from(i) * 0.1, 0.0]);
    let up = (1..=30).map(|i| [10.0, f64::from(i) * 0.1]);
    let points: Vec<[f64; 2]> = along.chain(up).chain([[20.0, 3.0], [20.0, 0.0]]).collect();
    line(&mut b, F, &points);
    let route = route(&b).unwrap();
    assert_lengths(&route, &[26.0]);
    assert_eq!(route.joined_to(0), [true, true]);
}

#[test]
fn a_branch_in_the_middle_of_a_track_and_a_crossing_are_junctions() {
    let mut b = with_pads(&[[0.0, 0.0], [20.0, 0.0], [8.0, 6.0]]);
    line(&mut b, F, &[[0.0, 0.0], [20.0, 0.0]]);
    line(&mut b, F, &[[8.0, 0.0], [8.0, 6.0]]);
    assert_lengths(&route(&b).unwrap(), &[6.0, 8.0, 12.0]);
    // Another crosses it without an end near by.
    line(&mut b, F, &[[14.0, 3.0], [14.0, -2.0]]);
    assert_lengths(&route(&b).unwrap(), &[2.0, 3.0, 6.0, 6.0, 6.0, 8.0]);
}

#[test]
fn copper_drawn_twice_is_there_once() {
    let mut b = with_pads(&[[0.0, 0.0], [20.0, 0.0]]);
    line(&mut b, F, &[[0.0, 0.0], [12.0, 0.0], [20.0, 0.0]]);
    line(&mut b, F, &[[15.0, 0.0], [5.0, 0.0]]);
    line(&mut b, F, &[[0.0, 0.0], [12.0, 0.0]]);
    assert_lengths(&route(&b).unwrap(), &[20.0]);
}

#[test]
fn a_pad_between_two_tracks_joins_them_and_is_a_pin() {
    let mut b = with_pads(&[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]]);
    line(&mut b, F, &[[0.0, 0.0], [9.9, 0.0]]);
    line(&mut b, F, &[[10.1, 0.0], [20.0, 0.0]]);
    let route = route(&b).unwrap();
    assert_lengths(&route, &[9.9, 9.9]);
    let played = play(&route).unwrap();
    let delay = |pin| played.at_pin(pin).unwrap().1.delay.unwrap();
    assert!(delay(2) > delay(1) && delay(1) > 0.0);
}

#[test]
fn a_ring_of_tracks_is_followed_both_ways_round() {
    let mut b = with_pads(&[[0.0, 0.0], [20.0, 0.0]]);
    line(
        &mut b,
        F,
        &[
            [0.0, 0.0],
            [5.0, 0.0],
            [5.0, 5.0],
            [15.0, 5.0],
            [15.0, 0.0],
            [20.0, 0.0],
        ],
    );
    line(&mut b, F, &[[5.0, 0.0], [15.0, 0.0]]);
    let route = route(&b).unwrap();
    assert_lengths(&route, &[5.0, 5.0, 10.0, 20.0]);
    assert!(play(&route).unwrap().is_quiet());
}

#[test]
fn a_barrel_takes_as_long_as_light_in_the_laminate() {
    let mut b = laminated(4, 0.4);
    for layer in [1, 2] {
        copper(&mut b, GND, LayerId(layer), vec![slab(-20.0, -20.0, 60.0, 20.0)]);
    }
    for (name, x, layer) in [("U0", 0.0, F), ("U1", 20.0, LayerId(3))] {
        let pad = smd("1", Point::ZERO, PadShape::Rect, 0.4, 0.4, A, layer);
        add(&mut b, part(name, Point::mm(x, 0.0), vec![pad]));
    }
    line(&mut b, F, &[[0.0, 0.0], [10.0, 0.0]]);
    line(&mut b, LayerId(3), &[[10.0, 0.0], [20.0, 0.0]]);
    let apart = route(&b).unwrap();
    assert_eq!(apart.joined_to(0), [true, false]);
    assert!(play(&apart).unwrap().at_pin(1).is_none());

    via(&mut b, A, Point::mm(10.0, 0.0), 0.6, 0.3);
    let joined = route(&b).unwrap();
    assert_lengths(&joined, &[20.0]);
    let barrel = joined.lines[0].stretches.iter().find(|s| s.width == 0).unwrap();
    let stack = Stackup::new(&b).unwrap();
    let (height, permittivity) = stack.between(F, LayerId(3)).unwrap();
    assert!((height - 1.27e-3).abs() < 1e-4, "{height}");
    assert!((barrel.delay * LIGHT / (height * permittivity.sqrt()) - 1.0).abs() < 1e-9);
    // It has the impedance of the tracks on both sides, so it sends nothing back by itself.
    let tracks: Vec<f64> = joined.lines[0]
        .stretches
        .iter()
        .filter(|s| s.width > 0)
        .map(|s| s.ohms)
        .collect();
    let (low, high) = tracks
        .iter()
        .fold((f64::MAX, 0.0_f64), |(a, b), z| (a.min(*z), b.max(*z)));
    assert!(
        (low..=high).contains(&barrel.ohms),
        "{} in {low} to {high}",
        barrel.ohms
    );
}

#[test]
fn a_blind_via_does_not_reach_the_other_side() {
    let mut b = with_pads(&[[0.0, 0.0]]);
    let pad = smd("1", Point::ZERO, PadShape::Rect, 0.4, 0.4, A, LayerId(1));
    add(&mut b, part("U1", Point::mm(10.0, 0.0), vec![pad]));
    line(&mut b, F, &[[0.0, 0.0], [10.0, 0.0]]);
    via(&mut b, A, Point::mm(10.0, 0.0), 0.6, 0.3);
    assert_eq!(route(&b).unwrap().joined_to(0), [true, true]);
    let vias = std::sync::Arc::make_mut(&mut b.vias);
    vias[0].kind = ViaKind::Blind;
    vias[0].span = (F, F);
    assert_eq!(route(&b).unwrap().joined_to(0), [true, false]);
}

#[test]
fn a_copper_area_is_refused() {
    let mut b = with_pads(&[[0.0, 0.0], [20.0, 0.0]]);
    line(&mut b, F, &[[0.0, 0.0], [20.0, 0.0]]);
    copper(&mut b, A, F, vec![slab(5.0, -2.0, 9.0, 2.0)]);
    assert_eq!(route(&b).unwrap_err(), NoRoute::Area);
}

#[test]
fn a_gap_in_the_plane_is_bridged_only_while_it_is_short() {
    let over_gap = |gap: f64| {
        let mut b = laminated(2, 0.2);
        copper(&mut b, GND, LayerId(1), vec![slab(-10.0, -10.0, 10.0, 10.0)]);
        copper(&mut b, GND, LayerId(1), vec![slab(10.0 + gap, -10.0, 40.0 + gap, 10.0)]);
        for (name, x) in [("U0", 0.0), ("U1", 30.0 + gap)] {
            let pad = smd("1", Point::ZERO, PadShape::Rect, 0.4, 0.4, A, F);
            add(&mut b, part(name, Point::mm(x, 0.0), vec![pad]));
        }
        line(&mut b, F, &[[0.0, 0.0], [30.0 + gap, 0.0]]);
        route(&b).unwrap()
    };
    let short = over_gap(4.0);
    let assumed: f64 = short.lines[0]
        .stretches
        .iter()
        .filter(|s| s.is_assumed)
        .map(Stretch::length)
        .sum();
    assert!((2.0..5.0).contains(&(assumed / 1e6)), "{assumed}");
    assert!(play(&short).is_ok());
    // 300 ps / 6 are about 9 mm at this speed.
    assert!(matches!(play(&over_gap(15.0)), Err(NoRoute::NoReturn(length)) if length > 12e6));
}

#[test]
fn nothing_is_said_without_a_plane_a_track_or_a_slow_enough_edge() {
    let mut b = laminated(2, 0.2);
    let pad = smd("1", Point::ZERO, PadShape::Rect, 0.4, 0.4, A, F);
    add(&mut b, part("U0", Point::ZERO, vec![pad.clone()]));
    add(&mut b, part("U1", Point::mm(0.0, 10.0), vec![pad]));
    line(&mut b, F, &[[0.0, 0.0], [20.0, 0.0]]);
    assert!(matches!(route(&b), Err(NoRoute::NoReturn(length)) if (length / 1e6 - 20.0).abs() < 0.01));
    copper(&mut b, GND, LayerId(1), vec![slab(-20.0, -20.0, 60.0, 20.0)]);
    let route = route(&b).unwrap();
    let stop = AtomicBool::new(false);
    assert_eq!(route.play(&wiring(20e-12), &stop).unwrap_err(), NoRoute::TooQuick);
    let from_far = Wiring {
        driver: 1,
        ..wiring(300e-12)
    };
    assert_eq!(route.play(&from_far, &stop).unwrap_err(), NoRoute::NoTrack);
    assert_eq!(
        route.play(&wiring(300e-12), &AtomicBool::new(true)).unwrap_err(),
        NoRoute::Stopped
    );
    assert_eq!(route.pins[0].at, Point::new(0, mm(0.0)));
}

#[test]
fn two_pads_with_only_a_via_between_them_have_no_track() {
    let mut b = with_pads(&[[0.0, 0.0]]);
    let below = smd("1", Point::ZERO, PadShape::Rect, 0.4, 0.4, A, LayerId(1));
    add(&mut b, part("U1", Point::ZERO, vec![below]));
    via(&mut b, A, Point::ZERO, 0.4, 0.2);
    assert_eq!(play(&route(&b).unwrap()).err(), Some(NoRoute::NoTrack));
}

#[test]
fn the_same_voltage_is_read_on_the_copper_and_at_the_pin() {
    let mut b = with_pads(&[[0.0, 0.0], [40.0, 0.0]]);
    line(&mut b, F, &[[0.0, 0.0], [40.0, 0.0]]);
    let route = route(&b).unwrap();
    let played = play(&route).unwrap();
    let end = usize::from(route.lines[0].ends[1] == route.pins[1].place);
    let (spot, part) = played.spot(0, end as f64).unwrap();
    let (trace, reading) = played.at_pin(1).unwrap();
    for (moment, volts) in trace.iter().enumerate() {
        let picture = played.picture(moment);
        let (a, b) = (picture[spot as usize], picture[spot as usize + 1]);
        assert!((a + (b - a) * part - volts).abs() < 1e-6);
    }
    let most = trace.iter().copied().fold(0.0, f32::max);
    assert!((f64::from(most) - 1.0 - reading.overshoot).abs() < 1e-3);
}

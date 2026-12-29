//! The length of a net while a track is on its way, against what is measured once it is laid.

mod common;

use std::sync::Arc;

use common::sketch::{at, pad, track};
use common::*;
use ecad_connect::Connectivity;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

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
        delay: connected.delay_of(net, delay, rules.via_delay(net)),
    }
}

/// The gauge just before a route through a via is laid, and the net as it is measured afterwards.
fn before_and_after(custom: &str) -> (Option<Gauge>, Measure) {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (-6.0, 0.0))]);
    board.thickness = mm(1.6);
    board.tracks = vec![track(1, 0, (-6.0, 0.0), (0.0, 0.0))].into();
    let rules = rules(&board, custom);
    let mut route = Route::start(Arc::new(World::new(rules.clone())), at((0.0, 0.0)), Options::on(TOP)).unwrap();
    route.move_to(at((4.0, 0.0)));
    route.change_layer(BOTTOM, Through::All);
    assert_eq!(route.fix(), Fixed::GoesOn);
    let preview = route.move_to(at((9.0, 3.0)));
    let world = World::new(rules.clone());
    let laid = [&preview.fixed, &preview.head];
    let gauge = gauge_with(&world, &laid, &|net| measure(&board, &rules, net));
    route.fix();
    let after = route.command().unwrap().on(&board).unwrap().board;
    (gauge, measure(&after, &rules, NetId(1)))
}

#[test]
fn it_is_what_the_net_measures_once_the_track_is_laid() {
    let (gauge, after) = before_and_after("(rule long (constraint length (min 15mm) (opt 18mm) (max 20mm)))");
    let gauge = gauge.unwrap();
    assert!((gauge.now - after.length as f64).abs() < 10.0, "{gauge:?} {after:?}");
    // 6 mm that were there, 4 on the top, the board, and 3 across and 2 straight on the bottom.
    let by_hand = 6e6 + 4e6 + 1.6e6 + 2e6 + 3e6 * 2f64.sqrt();
    assert!((gauge.now - by_hand).abs() < 10.0, "{gauge:?}");
    let target = gauge.target.unwrap();
    assert_eq!((target.least, target.aim, target.most), (Some(15e6), 18e6, Some(20e6)));
    assert!(gauge.is_met() && !gauge.in_time);
}

#[test]
fn a_rule_in_time_is_measured_in_time() {
    let (gauge, after) = before_and_after("(rule slow (constraint length (max 200ps)))");
    let gauge = gauge.unwrap();
    assert!(gauge.in_time);
    assert!((gauge.now / after.delay - 1.0).abs() < 1e-6, "{gauge:?} {after:?}");
}

#[test]
fn there_is_none_without_a_rule() {
    assert_eq!(before_and_after("").0, None);
}

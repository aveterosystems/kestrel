//! Loops on small boards: which of two layouts is the better one, and what can't be answered.

use ecad_model::{Board, PadJoin, PadShape, Point, Pour, Side, Zone};

use super::{Loop, LoopResult, Passed, inductance};
use crate::control::Control;
use crate::setup::Setup;
use crate::small_boards::{A, F, GND, add, board, part, slab, smd, track, via};
use crate::{Failure, small_boards};

/// A chip at the left with capacitors on its right, this many millimetres away, each joined to it by two tracks. The
/// lower layer is a ground plane.
fn with_capacitors(away: &[f64]) -> Board {
    on_layers(2, away)
}

fn on_layers(count: usize, away: &[f64]) -> Board {
    let mut b = board(count, 35.0, 1.5 / (count - 1) as f64);
    let two = |name: &str, x: f64| {
        let pad = |number, y, net| smd(number, Point::mm(0.0, y), PadShape::Rect, 0.8, 0.8, net, F);
        part(name, Point::mm(x, 0.0), vec![pad("1", -0.8, A), pad("2", 0.8, GND)])
    };
    add(&mut b, two("U1", 0.0));
    for (i, &x) in away.iter().enumerate() {
        add(&mut b, two(&format!("C{}", i + 1), x));
        track(&mut b, A, F, 0.5, Point::mm(0.0, -0.8), Point::mm(x, -0.8));
        track(&mut b, GND, F, 0.5, Point::mm(0.0, 0.8), Point::mm(x, 0.8));
    }
    let last = b.copper().last().unwrap();
    small_boards::copper(&mut b, GND, last, vec![slab(-6.0, -6.0, 16.0, 6.0)]);
    b
}

/// Takes the ground tracks away and goes to the plane by a via at each ground pad.
fn by_the_plane(b: &mut Board) {
    std::sync::Arc::make_mut(&mut b.tracks).retain(|t| t.net != GND);
    let places: Vec<f64> = b.footprints.iter().map(|f| f.place.at.x as f64 / 1e6).collect();
    for x in places {
        via(b, GND, Point::mm(x, 1.6), 0.6, 0.3);
        track(b, GND, F, 0.5, Point::mm(x, 0.8), Point::mm(x, 1.6));
    }
}

fn asked(capacitors: usize) -> Loop {
    let passed = |part, enters, leaves| Passed {
        part,
        enters: vec![enters],
        leaves: vec![leaves],
    };
    Loop {
        switches: vec![passed(0, 0, 1)],
        capacitors: (1..=capacitors).map(|c| passed(c, 1, 0)).collect(),
    }
}

fn solved(b: &Board, capacitors: usize) -> Result<LoopResult, Failure> {
    inductance(b, &Setup::default(), &asked(capacitors), &Control::default())
}

fn nanohenries(b: &Board) -> f64 {
    solved(b, 1).unwrap().henries * 1e9
}

fn problem(b: &Board) -> String {
    match solved(b, 1) {
        Err(Failure::Problems(all)) => all[0].text.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_loop_grows_with_the_way_to_the_capacitor_and_with_a_way_through_vias() {
    let [near, far] = [2.0, 6.0].map(|away| nanohenries(&with_capacitors(&[away])));
    let mut through = with_capacitors(&[2.0]);
    by_the_plane(&mut through);
    let through = nanohenries(&through);
    assert!(near * 2.0 < far, "{near} and {far} nH");
    assert!(near * 1.3 < through, "{near} and {through} nH");
}

/// Unused rings are often taken off inner layers, while the net has other copper there.
#[test]
fn a_via_passes_by_a_layer_that_it_has_no_ring_on() {
    let mut b = on_layers(4, &[2.0]);
    by_the_plane(&mut b);
    let all: Vec<_> = b.copper().collect();
    for via in std::sync::Arc::make_mut(&mut b.vias) {
        via.pads = [all[0], all[3]].into_iter().collect();
    }
    let without = nanohenries(&b);
    small_boards::copper(&mut b, GND, all[1], vec![slab(5.0, 4.0, 6.0, 5.0)]);
    let with = nanohenries(&b);
    assert!((with / without - 1.0).abs() < 0.02, "{with} and {without} nH");
}

#[test]
fn a_plane_closer_by_makes_a_loop_smaller() {
    let far = with_capacitors(&[4.0]);
    let mut close = far.clone();
    small_boards::gaps(&mut close, &[0.2]);
    let [far, close] = [far, close].map(|b| nanohenries(&b));
    assert!(close * 1.3 < far, "{close} and {far} nH");
}

#[test]
fn a_board_turned_round_or_seen_from_below_has_the_same_loop() {
    let upright = with_capacitors(&[3.0]);
    let mut below = upright.clone();
    let other = below.copper().last().unwrap();
    let swap = |layer| if layer == F { other } else { F };
    for f in std::sync::Arc::make_mut(&mut below.footprints) {
        let f = std::sync::Arc::make_mut(f);
        f.side = Side::Bottom;
        f.pads.iter_mut().for_each(|p| p.layers = [other].into_iter().collect());
    }
    std::sync::Arc::make_mut(&mut below.tracks)
        .iter_mut()
        .for_each(|t| t.layer = swap(t.layer));
    std::sync::Arc::make_mut(&mut below.shapes)
        .iter_mut()
        .for_each(|s| s.layer = swap(s.layer));
    let mut turned = upright.clone();
    let turn = |p: Point| Point::new(-p.y, p.x);
    for f in std::sync::Arc::make_mut(&mut turned.footprints) {
        let f = std::sync::Arc::make_mut(f);
        f.place.at = turn(f.place.at);
        // Angles count against the direction in which y runs down.
        f.place.angle = -90.0;
    }
    for t in std::sync::Arc::make_mut(&mut turned.tracks) {
        if let ecad_model::TrackShape::Line { start, end } = &mut t.shape {
            (*start, *end) = (turn(*start), turn(*end));
        }
    }
    for s in std::sync::Arc::make_mut(&mut turned.shapes) {
        if let ecad_model::ShapeKind::Polygon(rings) = &mut s.kind {
            rings.iter_mut().flatten().for_each(|p| *p = turn(*p));
        }
    }
    let [one, below, turned] = [upright, below, turned].map(|b| nanohenries(&b));
    assert!((below / one - 1.0).abs() < 1e-3, "{one} and {below} nH from below");
    assert!((turned / one - 1.0).abs() < 1e-3, "{one} and {turned} nH turned");
}

#[test]
fn the_nearer_of_two_capacitors_takes_more_of_the_current() {
    let found = solved(&with_capacitors(&[2.0, 5.0]), 2).unwrap();
    let [near, far] = [found.capacitors[0], found.capacitors[1]];
    assert!(
        (near.share + far.share - 1.0).abs() < 1e-3 && near.share > far.share,
        "{near:?} {far:?}"
    );
    assert!(
        near.alone < far.alone && found.henries < near.alone.unwrap(),
        "{near:?} {far:?}"
    );
}

#[test]
fn a_capacitor_that_is_not_joined_takes_no_current() {
    let mut b = with_capacitors(&[2.0, 5.0]);
    // The second one's supply track goes to nowhere.
    std::sync::Arc::make_mut(&mut b.tracks).remove(2);
    let found = solved(&b, 2).unwrap();
    assert!(found.capacitors[1].alone.is_none() && found.capacitors[1].share.abs() < 1e-3);
    let mut open = with_capacitors(&[2.0]);
    std::sync::Arc::make_mut(&mut open.tracks).remove(0);
    assert!(problem(&open).contains("aren't joined"));
}

#[test]
fn too_many_vias_are_refused() {
    let mut b = with_capacitors(&[2.0]);
    for i in 0..20_500 {
        let (column, row) = (i % 130, i / 130);
        let at = Point::mm(3.0 + f64::from(column) * 0.028, 2.0 + f64::from(row) * 0.024);
        via(&mut b, GND, at, 0.02, 0.01);
    }
    assert!(problem(&b).contains("Too many vias"));
}

#[test]
fn an_area_that_is_not_filled_has_to_be_filled_first() {
    let mut b = with_capacitors(&[2.0]);
    let layers = b.copper().collect();
    let outline = vec![slab(-6.0, -6.0, 16.0, 6.0)];
    let zone = Zone {
        name: None,
        net: GND,
        layers,
        outline,
        fills: vec![],
        priority: 0,
        clearance: 0,
        min_width: 0,
        join: PadJoin::Solid,
        spoke_gap: 0,
        spoke_width: 0,
        pour: Pour::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
    };
    std::sync::Arc::make_mut(&mut b.zones).push(zone.into());
    assert!(problem(&b).contains("fill"), "{}", problem(&b));
}

#[test]
fn the_current_of_one_ampere_crosses_a_track() {
    let found = solved(&with_capacitors(&[6.0]), 1).unwrap();
    let map = found.maps.iter().find(|m| m.layer == F).unwrap();
    let is_cut = |left: f64| (left..left + map.side).contains(&3e6);
    let across = map.squares.iter().filter(|s| s.net == A && is_cut(s.min[0]));
    let amperes: f64 = across.map(|s| s.density * map.side / 1e6).sum();
    assert!((amperes - 1.0).abs() < 0.02, "{amperes} A");
}

#[test]
fn it_stops_when_told_to() {
    let stop = std::sync::atomic::AtomicBool::new(true);
    let control = Control {
        stop: Some(&stop),
        ..Control::default()
    };
    let stopped = inductance(&with_capacitors(&[2.0]), &Setup::default(), &asked(1), &control);
    assert!(matches!(stopped, Err(Failure::Stopped)));
}

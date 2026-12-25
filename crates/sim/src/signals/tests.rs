//! Boards built by hand, whose vias and planes are known.

use std::sync::{Arc, Mutex};

use ecad_model::*;

use super::planes::{Barrel, Gap, Lines, Meets, Planes, Scattering, Store};
use super::*;
use crate::small_boards::{A, GND, board, copper, edge, round, slab, track, via};

const POWER: NetId = NetId(3);
/// Of the hole and the opening around it, in millimetres.
const HOLE: f64 = 0.3;
const OPENING: f64 = 0.45;

/// Planes with a round opening at each of these places.
fn plane(b: &mut Board, net: NetId, layer: u8, openings: &[(f64, f64)]) {
    let mut rings = vec![slab(-20.0, -20.0, 20.0, 20.0)];
    rings.extend(openings.iter().map(|&(x, y)| round(x, y, OPENING, 64)));
    copper(b, net, LayerId(layer), rings);
}

const EDGE: Edge = Edge { rise: 50e-12 };

/// Laminate of 0.2 mm between the layers.
fn blank(layers: usize) -> Board {
    let mut b = board(layers, 35.0, 0.2);
    for sheet in Arc::make_mut(&mut b.stackup) {
        sheet.permittivity = matches!(sheet.kind, StackKind::Core).then_some(4.2);
    }
    b
}

/// A track on two layers with a via at the middle of the board.
fn crossing(b: &mut Board, from: u8, to: u8) {
    let middle = Point::ZERO;
    track(b, A, LayerId(from), 0.2, Point::mm(-5.0, 0.0), middle);
    track(b, A, LayerId(to), 0.2, middle, Point::mm(5.0, 0.0));
    via(b, A, middle, 0.6, HOLE);
}

fn found(b: &Board) -> Vec<LayerChange> {
    Review::new(b).unwrap().layer_changes(A, EDGE)
}

fn lost(b: &Board) -> Lost {
    let all = found(b);
    assert_eq!(all.len(), 1);
    all[0].lost.unwrap()
}

/// Ohms of its tracks, by the solver that is tested in `impedance`.
fn ohms(b: &Board) -> f64 {
    let review = Review::new(b).unwrap();
    let change = &review.nets.changes(Signal::of(b, A))[0];
    let [upper, lower] = review.ohms(change).unwrap();
    assert!(
        (upper / lower - 1.0).abs() < 1e-3 && (40.0..70.0).contains(&upper),
        "{upper} {lower}"
    );
    upper
}

/// The same as four layers with whole planes, given to the solver by hand.
fn planes_by_hand(grounds: &[[f64; 2]]) -> Planes {
    let barrel = |at: &[f64; 2], meets| Barrel {
        at: at.map(|v| v * 1e-3),
        radius: (HOLE / 2.0 + 0.02) * 1e-3,
        opening: OPENING * 1e-3,
        meets: vec![meets; 2],
    };
    let mut barrels = vec![barrel(&[0.0; 2], Meets::Open)];
    barrels.extend(grounds.iter().map(|at| barrel(at, Meets::Joined)));
    let gaps = vec![Gap {
        height: 0.2e-3,
        permittivity: 4.2,
    }];
    Planes {
        gaps,
        signals: 1,
        barrels,
        end: None,
    }
}

fn lines(ohms: f64) -> Lines<'static> {
    Lines {
        drive: &[1.0],
        ohms: [ohms; 2],
    }
}

fn by_hand(grounds: &[[f64; 2]], ohms: f64) -> f64 {
    super::lost(Some(&planes_by_hand(grounds)), &lines(ohms), EDGE, &Store::default()).unwrap()
}

fn around(range: Lost, figure: f64) {
    let wanted = Lost::between(figure, figure);
    assert!(
        (range.least / wanted.least - 1.0).abs() < 0.01,
        "{range:?} for {wanted:?}"
    );
    assert!(
        (range.most / wanted.most - 1.0).abs() < 0.01,
        "{range:?} for {wanted:?}"
    );
}

#[test]
fn a_board_is_read_as_it_is_drawn() {
    let mut b = blank(4);
    crossing(&mut b, 0, 3);
    plane(&mut b, GND, 1, &[(0.0, 0.0)]);
    plane(&mut b, GND, 2, &[(0.0, 0.0)]);
    let bare = lost(&b);
    around(bare, by_hand(&[], ohms(&b)));
    // One that joins the planes counts, and one of another net does not.
    via(&mut b, POWER, Point::mm(-1.0, 0.0), 0.6, HOLE);
    assert_eq!(lost(&b), bare);
    via(&mut b, GND, Point::mm(1.0, 0.0), 0.6, HOLE);
    let mended = lost(&b);
    around(mended, by_hand(&[[1.0, 0.0]], ohms(&b)));
    assert!(mended.most < bare.most / 2.0);
}

#[test]
fn a_quick_look_only_clears_what_loses_nothing() {
    // More ground vias than the first look takes in, all of them on one side.
    let seen = |rise: f64| {
        let mut b = blank(4);
        crossing(&mut b, 0, 3);
        plane(&mut b, GND, 1, &[(0.0, 0.0)]);
        plane(&mut b, GND, 2, &[(0.0, 0.0)]);
        for i in 0..24 {
            let (along, row) = (f64::from(i % 6), f64::from(i / 6));
            via(&mut b, GND, Point::mm(3.0 + row, along - 2.5), 0.5, HOLE);
        }
        let review = Review::new(&b).unwrap();
        let change = &review.nets.changes(Signal::of(&b, A))[0];
        let edge = Edge { rise };
        let crossed = review.returns.crossed(change, review.probe.stack(), edge).unwrap();
        let ohms = review.ohms(change).unwrap();
        let drive = &[1.0];
        let whole = review.between(&crossed, &Lines { drive, ohms }, edge).unwrap();
        (whole, review.lost(change, edge).unwrap())
    };
    let (whole, told) = seen(50e-12);
    assert!(whole.stands_out() && told == whole, "{told:?} {whole:?}");
    let (whole, told) = seen(500e-12);
    assert!(!told.stands_out() && told.least == 0.0, "{told:?}");
    assert!(told.most >= whole.most, "{told:?} {whole:?}");
}

#[test]
fn many_signals_are_each_worked_out_with_their_own_edge() {
    let mut b = blank(4);
    crossing(&mut b, 0, 3);
    let far = Point::mm(9.0, 9.0);
    track(&mut b, POWER, LayerId(0), 0.2, Point::mm(4.0, 9.0), far);
    track(&mut b, POWER, LayerId(3), 0.2, far, Point::mm(14.0, 9.0));
    via(&mut b, POWER, far, 0.6, HOLE);
    for layer in [1, 2] {
        plane(&mut b, GND, layer, &[(0.0, 0.0), (9.0, 9.0)]);
    }
    let review = Review::new(&b).unwrap();
    let asked = [(A, 50e-12), (POWER, 400e-12)].map(|(net, rise)| (Signal::of(&b, net), Edge { rise }));
    let heard = Mutex::new(vec![]);
    let stop = AtomicBool::new(false);
    let ask = || {
        review.every(&asked, &stop, |signal, edge, all| {
            heard.lock().unwrap().push((signal, edge, all))
        })
    };
    ask();
    let mut found = std::mem::take(&mut *heard.lock().unwrap());
    found.sort_by_key(|f| f.0.net.0);
    let wanted = asked.map(|(signal, edge)| (signal, edge, review.layer_changes(signal.net, edge)));
    assert_eq!(found, wanted);
    let most = |i: usize| found[i].2[0].lost.unwrap().most;
    assert!(most(0) > 3.0 * most(1), "{} {}", most(0), most(1));
    // Nothing more is told once it was stopped.
    stop.store(true, Ordering::Relaxed);
    ask();
    assert!(heard.lock().unwrap().is_empty());
}

#[test]
fn thin_tracks_lose_less() {
    let lost_with = |width: f64| {
        let mut b = blank(4);
        crossing(&mut b, 0, 3);
        Arc::make_mut(&mut b.tracks)
            .iter_mut()
            .for_each(|t| t.width = mm(width));
        plane(&mut b, GND, 1, &[(0.0, 0.0)]);
        plane(&mut b, GND, 2, &[(0.0, 0.0)]);
        lost(&b).most
    };
    assert!(lost_with(0.08) < 0.8 * lost_with(0.35));
}

#[test]
fn an_inner_track_gives_a_range() {
    let mut b = blank(5);
    crossing(&mut b, 0, 3);
    for layer in [1, 2, 4] {
        plane(&mut b, GND, layer, &[(0.0, 0.0)]);
    }
    let range = lost(&b);
    assert!(range.least > 0.0 && range.most > 1.2 * range.least, "{range:?}");
    // Past a single plane the current may not have to cross anything.
    let mut b = blank(4);
    crossing(&mut b, 0, 2);
    plane(&mut b, GND, 1, &[(0.0, 0.0)]);
    plane(&mut b, GND, 3, &[(0.0, 0.0)]);
    let range = lost(&b);
    assert!(range.least == 0.0 && range.most > 0.01, "{range:?}");
}

#[test]
fn a_plane_of_another_net_is_passed_but_not_landed_on() {
    let mut b = blank(5);
    crossing(&mut b, 0, 4);
    plane(&mut b, GND, 1, &[(0.0, 0.0)]);
    plane(&mut b, POWER, 2, &[(0.0, 0.0), (1.0, 0.0)]);
    plane(&mut b, GND, 3, &[(0.0, 0.0)]);
    let bare = lost(&b);
    via(&mut b, GND, Point::mm(1.0, 0.0), 0.6, HOLE);
    assert!(lost(&b).most < bare.most / 2.0);

    let mut b = blank(4);
    crossing(&mut b, 0, 3);
    plane(&mut b, GND, 1, &[(0.0, 0.0)]);
    plane(&mut b, POWER, 2, &[(0.0, 0.0)]);
    assert_eq!(found(&b)[0].lost, Err(Unknown::OtherNet(GND, POWER)));
}

#[test]
fn what_was_not_proven_is_not_told() {
    let mut b = blank(2);
    crossing(&mut b, 0, 1);
    assert_eq!(found(&b)[0].lost, Err(Unknown::NoPlane));

    let mut b = blank(4);
    crossing(&mut b, 0, 3);
    plane(&mut b, GND, 1, &[(0.0, 0.0)]);
    // Ends half a millimetre to the left of the via.
    copper(&mut b, GND, LayerId(2), vec![slab(-20.0, -20.0, -0.5, 20.0)]);
    assert_eq!(found(&b)[0].lost, Err(Unknown::Broken(LayerId(2))));

    let mut b = blank(4);
    crossing(&mut b, 0, 3);
    plane(&mut b, GND, 1, &[(0.0, 0.0)]);
    plane(&mut b, GND, 2, &[(0.0, 0.0)]);
    let quick = Review::new(&b).unwrap().layer_changes(A, Edge { rise: 20e-12 });
    assert_eq!(quick[0].lost, Err(Unknown::TooQuick));

    // A via that stays on one layer changes nothing.
    let mut b = blank(4);
    crossing(&mut b, 0, 0);
    assert!(found(&b).is_empty());
}

#[test]
fn halves_of_a_pair_change_together() {
    let mut b = blank(4);
    let nets = Arc::make_mut(&mut b.nets);
    (nets[1].name, nets[3].name) = ("D+".into(), "D-".into());
    let ends = [(A, -0.5), (POWER, 0.5)];
    for (net, y) in ends {
        let middle = Point::mm(0.0, y);
        track(&mut b, net, LayerId(0), 0.2, Point::mm(-5.0, y), middle);
        track(&mut b, net, LayerId(3), 0.2, middle, Point::mm(5.0, y));
        via(&mut b, net, middle, 0.6, HOLE);
    }
    let openings = ends.map(|(_, y)| (0.0, y));
    plane(&mut b, GND, 1, &openings);
    plane(&mut b, GND, 2, &openings);
    let pair = found(&b);
    assert_eq!((pair.len(), pair[0].vias.as_slice()), (1, &[0, 1][..]));
    // What one half loses the other nearly makes up for.
    assert!(pair[0].lost.unwrap().least < by_hand(&[], ohms(&b)) / 5.0);
    // Far apart, each is on its own.
    Arc::make_mut(&mut b.vias)[1].at = Point::mm(0.0, 9.0);
    assert!(found(&b).iter().all(|c| c.vias.len() == 1));
}

#[test]
fn a_via_near_the_edge_of_the_board_loses_more() {
    let lost_at = |far: f64| {
        let mut b = blank(4);
        crossing(&mut b, 0, 3);
        for layer in [1, 2] {
            let rings = vec![slab(-20.0, -20.0, far, 20.0), round(0.0, 0.0, OPENING, 64)];
            copper(&mut b, GND, LayerId(layer), rings);
        }
        edge(&mut b, slab(-20.0, -20.0, far, 20.0));
        lost(&b).least
    };
    let (near, middle, far) = (lost_at(2.0), lost_at(10.0), lost_at(16.0));
    // Half of the space is gone, so the waves leave with up to twice the ease.
    assert!((1.5..2.0).contains(&(near / far)), "{near} {far}");
    // An echo that comes after the edge is over changes nothing.
    assert!((middle / far - 1.0).abs() < 0.05, "{middle} {far}");
}

#[test]
fn an_edge_only_feels_what_it_can_reach_in_time() {
    // A fence of ground vias on a ring around the signal.
    let fenced = |far: f64| {
        let turn = |i: u32| f64::from(i) / 16.0 * std::f64::consts::TAU;
        let ring: Vec<[f64; 2]> = (0..16).map(|i| [far * turn(i).cos(), far * turn(i).sin()]).collect();
        by_hand(&ring, 50.0)
    };
    let open = by_hand(&[], 50.0);
    assert!(fenced(1.0) < open / 5.0);
    let there_and_back = EDGE.reach(4.2) * 1e3;
    assert!((fenced(there_and_back) / open - 1.0).abs() < 1e-3);
}

#[test]
fn where_nothing_comes_back_time_does_not_matter() {
    // The energy is then also what each steady frequency loses, by its share of the edge.
    let planes = planes_by_hand(&[]);
    let steady = |x: f64| {
        let hertz = x / (std::f64::consts::TAU * EDGE.rise / 1.683_242);
        let found = Scattering::new(&planes, hertz.into(), &lines(50.0), &Store::default());
        (-x * x).exp() * found.unwrap().lost()
    };
    let sum: f64 = (1..=60).map(|i| steady(f64::from(i) * 0.05)).sum();
    let mean = sum * 0.05 / (std::f64::consts::PI.sqrt() / 2.0);
    assert!(
        (by_hand(&[], 50.0) / mean - 1.0).abs() < 0.02,
        "{} {mean}",
        by_hand(&[], 50.0)
    );
}

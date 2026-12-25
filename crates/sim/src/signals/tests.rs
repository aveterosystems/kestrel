//! Boards built by hand, whose vias and planes are known.

use std::sync::Arc;

use ecad_model::*;

use super::planes::{Barrel, Gap, Lines, Meets, Planes, Scattering, Store};
use super::*;
use crate::small_boards::{A, GND, board, copper, round, slab, track, via};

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
    Review::new(b).unwrap().layer_changes(A, 5e9)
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
fn by_hand(grounds: &[[f64; 2]], ohms: f64) -> f64 {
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
    let planes = Planes {
        gaps,
        signals: 1,
        barrels,
    };
    let lines = Lines {
        drive: &[1.0],
        ohms: [ohms; 2],
    };
    Scattering::new(&planes, 5e9, &lines, &Store::default()).unwrap().lost()
}

#[test]
fn a_board_is_read_as_it_is_drawn() {
    let mut b = blank(4);
    crossing(&mut b, 0, 3);
    plane(&mut b, GND, 1, &[(0.0, 0.0)]);
    plane(&mut b, GND, 2, &[(0.0, 0.0)]);
    let bare = lost(&b);
    assert_eq!(bare.least, bare.most);
    assert!((bare.most / by_hand(&[], ohms(&b)) - 1.0).abs() < 0.01, "{bare:?}");
    // One that joins the planes counts, and one of another net does not.
    via(&mut b, POWER, Point::mm(-1.0, 0.0), 0.6, HOLE);
    assert_eq!(lost(&b), bare);
    via(&mut b, GND, Point::mm(1.0, 0.0), 0.6, HOLE);
    let mended = lost(&b);
    assert!(
        (mended.most / by_hand(&[[1.0, 0.0]], ohms(&b)) - 1.0).abs() < 0.01,
        "{mended:?}"
    );
    assert!(mended.most < bare.most / 2.0);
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
    assert!(pair[0].lost.unwrap().most < by_hand(&[], ohms(&b)) / 5.0);
    // Far apart, each is on its own.
    Arc::make_mut(&mut b.vias)[1].at = Point::mm(0.0, 9.0);
    assert!(found(&b).iter().all(|c| c.vias.len() == 1));
}

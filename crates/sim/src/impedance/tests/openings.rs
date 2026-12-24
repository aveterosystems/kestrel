//! A track across the opening that its own via needs in the plane, against Maxwell's equations.
//!
//! `crates/sim/tests/via_opening.py` solves the same place in three dimensions, where nothing is taken to go on for
//! ever. What it prints is quoted here.

use std::sync::Arc;

use ecad_model::{Board, LayerId, NetId, Point, Via, ViaKind, Zone, mm};

use super::Sheet::{Copper, Core, Prepreg};
use super::along::{area, track};
use super::{board, compare};
use crate::Control;
use crate::impedance::{Follower, Stackup};

const TOP: LayerId = LayerId(0);
const SECOND: LayerId = LayerId(1);
const THIRD: LayerId = LayerId(2);
const GROUND: NetId = NetId(1);
const SIGNAL: NetId = NetId(2);

/// Metres a second along this track.
const SPEED: f64 = 1.672e8;

/// A plane with a round opening of 0.81 mm about the middle of the board.
fn opened() -> Arc<Zone> {
    let mut zone = area(GROUND, SECOND, (-10.0, -5.0), (10.0, 5.0));
    let around = (0..=72).map(|i| Point::mm(0.405, 0.0).rotated(-5.0 * f64::from(i)));
    // One line, in along a cut and out again, as KiCad fills it.
    let edge = Point::mm(10.0, 0.0);
    let corners = [(10.0, 5.0), (-10.0, 5.0), (-10.0, -5.0), (10.0, -5.0)].map(|(x, y)| Point::mm(x, y));
    let outline = [edge].into_iter().chain(corners).chain([edge]).chain(around);
    Arc::make_mut(&mut zone).fills[0].outline = outline.collect();
    zone
}

/// With a via whose pad is so wide, in millimetres.
fn over_the_opening(pad: f64) -> Board {
    let mut board = board(&[
        Copper(35.0, 0.0),
        Prepreg(100.0, 4.5, 0.0),
        Copper(18.0, 0.0),
        Core(325.0, 4.5, 0.0),
        Copper(35.0, 0.0),
    ]);
    board.zones = Arc::new(vec![opened(), area(GROUND, THIRD, (-10.0, -5.0), (10.0, 5.0))]);
    board.tracks = Arc::new(vec![track(SIGNAL, TOP, (-3.0, 0.0), (3.0, 0.0))]);
    board.vias = Arc::new(vec![Via {
        at: Point::ZERO,
        size: mm(pad),
        drill: mm(0.1),
        kind: ViaKind::Through,
        span: (TOP, THIRD),
        pads: [TOP].into_iter().collect(),
        net: SIGNAL,
        locked: false,
        src: None,
    }]);
    board
}

/// What the place adds to the line, in picoseconds: its inductance over the line's impedance, less its capacitance
/// times that. Half of it over the time an edge takes is the share of the edge that comes back.
fn added(board: &Board) -> f64 {
    let mut follower = Follower::new(Stackup::new(board).unwrap());
    let found = follower.along_net(board, SIGNAL, None, &Control::default()).unwrap();
    let line = found.pieces[0].impedance.unwrap();
    let each = found.pieces.iter().map(|p| {
        let off = p.impedance.unwrap() / line;
        p.from.distance(p.to) * 1e-9 * (off - 1.0 / off)
    });
    each.sum::<f64>() / SPEED * 1e12
}

#[test]
fn an_opening_does_what_it_does_in_three_dimensions() {
    // No wider than the track, so that only the opening is left.
    compare("Opening alone", added(&over_the_opening(0.15)), 4.89, 3.0);
    compare("Opening with the via's pad", added(&over_the_opening(0.4)), 3.41, 3.0);
}

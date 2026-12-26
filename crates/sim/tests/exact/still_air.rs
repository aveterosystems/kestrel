//! Warm boards in still air, against the air and the board solved together: the kelvin on average over what is heated
//! are those that `tests/air_and_board.py` prints for boards that lie flat and `tests/air_upright.py` for boards that
//! stand.

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{heat, heated, rise, say, setup};

/// A pad with hardly any copper that gives off `watts`. The laminate stands in for copper by carrying more heat along,
/// and hardly resists heat from face to face, so that the air decides.
fn warm(stands: Standing, pad: (PadShape, f64, f64), outline: Vec<Point>, along: f64, watts: f64) -> Heat {
    let mut b = board(1, 0.1, 1.6);
    edge(&mut b, outline);
    let (shape, wide, high) = pad;
    add(
        &mut b,
        part("X", Point::ZERO, vec![smd("1", Point::ZERO, shape, wide, high, A, F)]),
    );
    let mut s = setup();
    s.air.board = stands;
    s.laminate = Laminate { through: 20.0, along };
    heat(&b, &heated(s, watts))
}

#[test]
fn round_spots() {
    for (spot, outside, along, watts, solved) in [
        (16.0, 105.4, 0.49, 0.5, 44.6),
        (16.0, 105.4, 9.0, 2.0, 39.5),
        (16.0, 105.4, 50.0, 3.0, 26.8),
        (8.0, 40.0, 18.0, 1.0, 37.5),
    ] {
        let disc = (PadShape::Circle, spot, spot);
        let h = warm(Standing::Flat, disc, round(0.0, 0.0, outside / 2.0, 180), along, watts);
        // Each ring has the same area.
        let mean = (0..20)
            .map(|i| rise(&h, spot / 2.0 * ((i as f64 + 0.5) / 20.0).sqrt(), 0.0))
            .sum::<f64>()
            / 20.0;
        let name = format!("spot of {spot} mm, {along} W/mK, K");
        assert!(say(&name, mean, solved, h.error) < 0.05);
    }
}

#[test]
fn level_tracks() {
    let long = 400.0;
    for (stands, high, wide, along, watts, solved) in [
        (Standing::Flat, 142.2, 2.54, 0.6, 10.0, 31.3),
        (Standing::Upright, 142.0, 2.54, 0.6, 10.0, 27.2),
        (Standing::Upright, 100.0, 10.0, 9.1, 40.0, 32.1),
        (Standing::Upright, 100.0, 10.0, 51.8, 60.0, 31.2),
    ] {
        let outline = slab(-long / 2.0, -high / 2.0, long / 2.0, high / 2.0);
        let track = (PadShape::Rect, long, wide);
        let h = warm(stands, track, outline, along, watts * long / 1000.0);
        let mean = (0..20)
            .map(|i| rise(&h, 0.0, wide * ((i as f64 + 0.5) / 20.0 - 0.5)))
            .sum::<f64>()
            / 20.0;
        let name = format!("{stands:?}, track of {wide} mm, {along} W/mK, K");
        assert!(say(&name, mean, solved, h.error) < 0.05);
    }
}

/// How warm the board is away from what heats it, which the air decides as much as the laminate: millimetres from the
/// middle of a track, downwards on a board that stands, and the kelvin there.
#[test]
fn beside_a_track() {
    for (stands, along, watts, solved) in [
        (
            Standing::Flat,
            0.75,
            14.13,
            [(10.0, 13.4), (20.0, 5.2), (30.0, 2.4)].as_slice(),
        ),
        (Standing::Flat, 1.06, 16.29, &[(10.0, 15.9), (20.0, 6.9), (30.0, 3.4)]),
        (
            Standing::Upright,
            0.75,
            16.84,
            &[(10.0, 9.4), (-10.0, 17.0), (-20.0, 9.4), (-40.0, 4.6), (-60.0, 3.1)],
        ),
        (
            Standing::Upright,
            1.06,
            19.33,
            &[(10.0, 11.9), (-10.0, 18.9), (-20.0, 10.8), (-40.0, 5.4), (-60.0, 3.6)],
        ),
    ] {
        let (long, high) = (400.0, 142.0);
        let outline = slab(-long / 2.0, -high / 2.0, long / 2.0, high / 2.0);
        let track = (PadShape::Rect, long, 2.5);
        let h = warm(stands, track, outline, along, watts * long / 1000.0);
        for &(away, solved) in solved {
            let name = format!("{stands:?}, {along} W/mK, {away} mm away, K");
            assert!(say(&name, rise(&h, 0.0, away), solved, h.error) < 0.12);
        }
    }
}

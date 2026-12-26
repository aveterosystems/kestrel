//! One part on the board of SEMI G42-88, 116 × 78 × 1.6 mm (page 37).

use super::package::{II, III, fit};
use super::tracks::{path, row};
use super::{surroundings, wind};
use crate::*;

/// The middle of the part, from the upper left corner of figure 3.9. Figure 5.2 has the edge 26 mm from it too.
const MIDDLE: [f64; 2] = [25.75, 53.6];

/// Tables 3.13 and 5.2: 3 W, with the air at 17 °C.
#[test]
#[ignore = "slow"]
fn one_part() {
    let mut t = Table::new("Eveloy, small board");
    let mut b = board(2, 35.0, 1.6);
    edge(&mut b, slab(0.0, 0.0, 78.0, 116.0));
    for layer in [F, B] {
        draw(&mut b, layer);
    }
    fit(&mut b, "U", MIDDLE);
    let measured = [
        ("design II", II, 0.0, 80.6),
        ("design II", II, 1.0, 67.3),
        ("design II", II, 2.0, 58.8),
        ("design II", II, 4.0, 48.2),
        ("design III", III, 0.0, 74.4),
        ("design III", III, 2.0, 54.8),
        ("design III", III, 4.0, 44.0),
    ];
    for (name, design, speed, celsius) in measured {
        let (s, h) = warmed(&b, "U", 3.0, |s| {
            surroundings(s, 17.0, speed, WindFrom::Left);
            s.parts = vec![design.heat("U", 3.0)];
        });
        t.row(
            &format!("{name}, {}", wind(speed)),
            rise_in(&h, &s, h.parts[0].junction.unwrap() - 17.0),
            celsius - 17.0,
        );
    }
    t.finish();
}

/// Millimetres from one track to the next in figure 3.9, and how wide the close ones are: figure 4.12 has copper on 0.595
/// of them.
const APART: f64 = 1.22;
const CLOSE: f64 = 0.595 * APART;
/// How much of the copper of figure 4.12 is there. Page 119 says that the conductivities were halved, but the figure has
/// them whole. The temperatures the camera saw along the board (figure 5.2) and the author's own ask for 0.3 to 0.5 of
/// it, and half is what the page says. It is inferred, so this board does not count as one that is known.
const THERE: f64 = 0.5;

/// Figure 3.9, the same on both sides, measured to 0.2 mm. A side of the part has 40 leads but only some 24 tracks, which
/// run on under it. `THERE` makes them narrower, as it is the copper that counts and not its shape.
fn draw(b: &mut Board, layer: LayerId) {
    let mut line = |wide: f64, places: &[[f64; 2]]| path(b, layer, wide * THERE, places);
    let [x, y] = MIDDLE;
    // Under the part the tracks end along two slanted lines, clear of a bare spot in the middle.
    let inner = |off: f64| 4.1 + 0.46 * (off - 18.9).max(0.0);
    for x in row(25, APART, x) {
        line(CLOSE, &[[x, 25.6], [x, y - inner(x)]]);
        line(CLOSE, &[[x, y + inner(x)], [x, 77.1]]);
    }
    for y in row(23, APART, y) {
        let from = 19.1 + ((y - MIDDLE[1]).abs() - 2.8).max(0.0) / 0.52;
        line(CLOSE, &[[from, y], [57.6, y]]);
        line(CLOSE, &[[8.2, y], [10.9, y]]);
    }
    // One in three goes on.
    for x in row(9, 3.0 * APART, x) {
        line(0.78, &[[x, 7.9], [x, 25.6]]);
        line(0.78, &[[x, 77.1], [x, 98.0]]);
    }
    for y in row(7, 3.0 * APART, y) {
        line(0.78, &[[57.6, y], [69.2, y]]);
    }
    for y in row(12, 2.68, 24.1).chain(row(12, 2.68, 83.2)) {
        line(0.77, &[[42.4, y], [69.2, y]]);
    }
    for x in row(18, 3.94, 38.4) {
        copper(b, A, layer, vec![slab(x - 1.25, 104.8, x + 1.25, 114.7)]);
    }
}

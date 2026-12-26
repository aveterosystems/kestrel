//! Parts on more and more copper, measured by a diode on their chip.
//!
//! TI's SNVA036 and its data sheet of the LM1117 draw the same board with the same copper, and disagree: with SOT-223
//! on one square inch the note has 39 K/W on 2 oz, and the data sheet 66 on 1 oz.

use crate::*;

/// Square inches of copper around the part in layouts 1 to 6.
const INCHES: [f64; 6] = [0.0123, 0.066, 0.3, 0.53, 0.76, 1.0];

/// Its pads, its name and the outline of its body.
type Package = (Vec<Pad>, &'static str, Vec<Point>);

/// SOT-223 as TI's SNVA036 has it. Pages 8 and 9 give the board, 4.5 × 5 × 0.062 inches with 2 oz of copper and
/// 0.29 W/mK, and the still air of a box of one cubic foot. Page 2 has 12 K/W between the chip and the pad. The power is
/// not given, so there is an answer at 1 W, and one at the power that brings the chip to 150 °C, which is what figure 4
/// on page 4 draws.
#[test]
#[ignore = "slow"]
fn transistor_of_the_note() {
    let mut t = Table::new("TI SNVA036");
    for (i, kelvin) in [112.0, 87.0, 60.0, 50.5, 44.0, 39.0].into_iter().enumerate() {
        let b = test_board(i, 70.0, sot_223);
        for (watts, name) in [(1.0, "1 W"), (125.0 / kelvin, "to 150 °C")] {
            t.row(
                &format!("SOT-223, {} sq in, {name}", INCHES[i]),
                chip(&b, watts, 12.0),
                kelvin * watts,
            );
        }
    }
    t.finish();
}

/// Two packages as the data sheet of the LM1117 has them (TI, SNOS412Q, table 9-2, "test results"), SOT-223 on 1 oz and
/// TO-252 on 2 oz (figures 9-11 and 9-12). Figures 9-17 and 9-18 draw the copper, and the board is that of the note.
/// Page 6 has 10.4 K/W from the chip to the board for SOT-223 and 1.3 to the tab of TO-252. The power is that of
/// figures 9-15 and 9-16, which brings the chip to 125 °C.
#[test]
#[ignore = "slow"]
fn regulator_of_the_data_sheet() {
    let mut t = Table::new("TI LM1117");
    let sot = [136.0, 123.0, 84.0, 75.0, 69.0, 66.0];
    let dpak = [103.0, 87.0, 60.0, 54.0, 52.0, 47.0];
    for i in 0..6 {
        for (name, um, part, inside, kelvin) in [
            ("SOT-223", 35.0, sot_223 as fn(Point) -> _, 10.4, sot[i]),
            ("TO-252", 70.0, to_252, 1.3, dpak[i]),
        ] {
            let b = test_board(i, um, part);
            let watts = 100.0 / kelvin;
            t.row(
                &format!("{name}, {} sq in, {watts:.2} W", INCHES[i]),
                chip(&b, watts, inside),
                100.0,
            );
        }
    }
    t.finish();
}

/// The rise of the chip of Q, `inside` K/W from its pads.
fn chip(b: &Board, watts: f64, inside: f64) -> Rise {
    let (s, h) = warmed(b, "Q", watts, |s| {
        s.parts[0].junction_to_board = Some(inside);
        s.laminate.through = 0.29;
    });
    rise_in(&h, &s, h.parts[0].junction.unwrap() - 25.0)
}

/// The board with a part on layout `i`. `part` gives its pads, the name of its package and its body, for the middle of
/// the small pad at the right of the layout.
fn test_board(i: usize, um: f64, of: fn(Point) -> Package) -> Board {
    let mut b = board(2, um, 1.575 - 2.0 * um * 1e-3);
    edge(&mut b, slab(0.0, 0.0, 114.3, 127.0));
    // The other layouts are bare copper on both sides of the same board.
    let drawn = |[x0, y0, x1, y1]: [f64; 4]| slab(across(x0), up(y0), across(x1), up(y1));
    for (n, pieces) in COPPER.iter().enumerate() {
        let net = if n == i { A } else { NetId::NONE };
        for &p in *pieces {
            copper(&mut b, net, F, vec![drawn(p)]);
        }
    }
    for p in COPPER_BELOW {
        copper(&mut b, NetId::NONE, B, vec![drawn(p)]);
    }
    let [x, y] = TABS[i];
    let (pads, name, body) = of(Point::mm(across(x), up(y)));
    let q = with_body(&b, part("Q", Point::ZERO, pads), name, body);
    add(&mut b, q);
    b
}

/// From the units of the drawing to millimetres.
fn across(x: f64) -> f64 {
    (x - 145.0) / 4.394
}

fn up(y: f64) -> f64 {
    (y - 177.0) / 4.394
}

/// Pages 10 and 11 of the note: the tab, three leads across from it, the middle one of the tab's own metal, and a body of
/// 6.5 × 3.5 mm in the middle.
fn sot_223(at: Point) -> Package {
    let far = 27.5 / 4.394;
    let lead = |n, up, net| smd(n, at + Point::mm(-far, up), PadShape::Rect, 1.14, 1.14, net, F);
    let pads = vec![
        smd("2", at, PadShape::Rect, 1.1, 3.3, A, F),
        lead("1", -2.3, NetId::NONE),
        lead("2", 0.0, A),
        lead("3", 2.3, NetId::NONE),
    ];
    let [x, y] = [at.x, at.y].map(ecad_model::to_mm);
    let x = x - far / 2.0;
    (pads, "SOT-223", slab(x - 1.75, y - 3.25, x + 1.75, y + 3.25))
}

/// The tab of TO-252 fills the middle of each layout, 5.9 × 6.6 mm, with its leads to the left (JEDEC TO-252).
fn to_252(at: Point) -> Package {
    let [x, y] = [at.x, at.y].map(ecad_model::to_mm);
    let x = x + 0.55 - 5.9;
    let lead = |n, up| smd(n, Point::mm(x - 2.4, y + up), PadShape::Rect, 2.0, 1.0, NetId::NONE, F);
    let pads = vec![
        smd("2", Point::mm(x + 2.95, y), PadShape::Rect, 5.9, 6.0, A, F),
        lead("1", -2.28),
        lead("3", 2.28),
    ];
    (pads, "TO-252", slab(x - 1.0, y - 3.3, x + 5.1, y + 3.3))
}

/// Where the tabs of the six parts are soldered, and the copper of layouts 1 to 6, 13 to 16 and 7 to 11, in the units of
/// the drawing on page 11.
const TABS: [[f64; 2]; 6] = [
    [219.5, 219.0],
    [219.5, 272.0],
    [219.5, 353.0],
    [219.5, 476.0],
    [219.5, 610.0],
    [597.5, 635.0],
];
const COPPER: [&[[f64; 4]]; 8] = [
    &[
        [217.0, 212.0, 222.0, 226.5],
        [189.5, 206.5, 194.5, 211.5],
        [189.5, 216.5, 194.5, 221.5],
        [189.5, 227.5, 194.5, 232.5],
    ],
    &[[196.0, 258.0, 222.0, 287.0], [188.0, 268.0, 196.0, 277.0]],
    &[
        [184.0, 306.0, 228.0, 338.0],
        [195.0, 338.0, 222.0, 368.0],
        [184.0, 368.0, 228.0, 401.0],
    ],
    &[
        [172.0, 418.0, 238.0, 462.0],
        [196.0, 462.0, 222.0, 491.0],
        [172.0, 491.0, 238.0, 534.0],
    ],
    &[
        [161.0, 547.0, 250.0, 595.0],
        [196.0, 595.0, 222.0, 626.0],
        [161.0, 626.0, 250.0, 673.0],
    ],
    &[
        [526.0, 569.0, 637.0, 620.0],
        [572.0, 620.0, 600.0, 651.0],
        [526.0, 651.0, 637.0, 702.0],
    ],
    &[
        [560.0, 192.0, 604.0, 252.0],
        [548.0, 271.0, 615.0, 341.0],
        [543.0, 360.0, 620.0, 441.0],
        [537.0, 459.0, 626.0, 549.0],
    ],
    &[
        [377.0, 232.0, 404.0, 261.0],
        [377.0, 305.0, 404.0, 334.0],
        [377.0, 397.0, 404.0, 426.0],
        [377.0, 506.0, 404.0, 535.0],
        [377.0, 629.0, 404.0, 658.0],
    ],
];
const COPPER_BELOW: [[f64; 4]; 5] = [
    [365.0, 221.0, 415.0, 271.0],
    [355.0, 284.0, 425.0, 354.0],
    [347.0, 368.0, 433.0, 454.0],
    [340.0, 471.0, 440.0, 571.0],
    [334.0, 588.0, 446.0, 700.0],
];

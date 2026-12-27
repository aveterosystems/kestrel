//! A PQFP of 28 mm with 208 leads, alone on the board of JESD51-3 (pages 88 to 90). Its slug shows underneath.

use super::surroundings;
use super::tracks::path;
use crate::*;

/// K/W from the chip to a board of one temperature and to a cold top, by `tests/pqfp_package.py`.
const TO_BOARD: f64 = 5.65;
const TO_TOP: f64 = 4.62;
/// Square millimetres of the slug in figure 3.53, at its widest.
const SLUG: f64 = 356.0;

/// Kelvin of the chip when the air is solved together with the board, by `tests/air_over_part.py`. It shares no code with
/// the crate, but has the same drawing and the same network for the part.
const SOLVED: f64 = 20.0;

/// Table 3.21: 2 W in air of 20 °C at 2 m/s. Of the two that were measured this is the sound one.
///
/// Both ways of solving it say that the board of the drawing would stay cooler than it was. What it was in the test is not
/// known, so nothing here is changed for it.
#[test]
#[ignore = "slow"]
fn part_with_208_leads() {
    let mut t = Table::new("Eveloy, 208 leads");
    let mut b = board(1, 70.0, 1.6);
    edge(&mut b, slab(0.0, 0.0, 101.6, 114.3));
    let [x, y] = [50.8, 50.0];
    let mut pads = vec![];
    // Figure 3.54: every side has a fan of 52 tracks, from the pitch of the leads to 1.27 mm. Figure 4.12 has copper
    // on 0.53 of it at the leads and 0.21 at the far end, which is a track of 0.27 mm at both.
    for side in 0..4 {
        for lead in 0..52 {
            let along = f64::from(lead) - 25.5;
            let turned = |along: f64, out: f64| match side {
                0 => [x + along, y - out],
                1 => [x + out, y + along],
                2 => [x - along, y + out],
                _ => [x - out, y - along],
            };
            path(
                &mut b,
                F,
                0.27,
                &[
                    turned(along * 0.5, 13.0),
                    turned(along * 0.5, 15.3),
                    turned(along * 1.27, 36.0),
                    turned(along * 1.27, 40.0),
                ],
            );
            let [px, py] = turned(along * 0.5, 15.05);
            let [wide, high] = if side % 2 == 0 { [0.22, 0.5] } else { [0.5, 0.22] };
            let at = Point::mm(px, py);
            pads.push(smd(
                &(side * 52 + lead).to_string(),
                at,
                PadShape::Rect,
                wide,
                high,
                A,
                F,
            ));
        }
    }
    let body = slab(x - 14.0, y - 14.0, x + 14.0, y + 14.0);
    let u = with_body(&b, part("U", Point::ZERO, pads), "PQFP-208", body);
    add(&mut b, u);
    let (s, h) = warmed(&b, "U", 2.0, |s| {
        surroundings(s, 20.0, 2.0, WindFrom::Left);
        s.parts = vec![PartHeat {
            part: "U".into(),
            watts: 2.0,
            junction_to_board: Some(TO_BOARD),
            junction_to_case: Some(TO_TOP),
            metal_mm2: Some(SLUG),
            height_mm: Some(3.75),
            stand_off_mm: Some(0.35),
            ..Default::default()
        }];
    });
    t.row(
        "208 leads, 2 m/s",
        rise_in(&h, &s, h.parts[0].junction.unwrap() - 20.0),
        26.4,
    );
    t.finish();
    let ours = h.parts[0].junction.unwrap() - 20.0;
    assert!((ours / SOLVED - 1.0).abs() < 0.08, "{ours} K");
}

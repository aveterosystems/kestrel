//! Two tracks that cross the board by one via, with thermocouples on the track and on the via
//! (Brooks and Adam, Signal Integrity Journal, 2019).
//!
//! Adam's case study 2 for TRM tells the same test in full: the air, the copper as cut and measured, the laminate as
//! measured, and where the thermocouples sat. It is the only test in the open with all of these.

use crate::*;

#[test]
#[ignore = "slow"]
fn track_and_via() {
    let mut t = Table::new("Brooks and Adam");
    for (mils, amps, track_c, via_c) in [
        (27.0, 4.75, 66.0, 64.5),
        (27.0, 6.65, 114.0, 109.0),
        (200.0, 4.75, 30.5, 31.5),
        (200.0, 8.55, 40.5, 44.5),
    ] {
        let [track, via] = rises(mils, amps);
        t.row(&format!("{mils} mil, track, {amps} A"), track, track_c - AIR);
        t.row(&format!("{mils} mil, via, {amps} A"), via, via_c - AIR);
    }
    t.finish();
}

const AIR: f64 = 25.0;

/// Kelvin on the upper track two thirds of the way from its pad to the via, and at the via.
///
/// The board's size is read from a photograph, and the plating of the via is what was ordered.
fn rises(mils: f64, amps: f64) -> [Rise; 2] {
    let inch = 25.4;
    let mut b = board(2, 53.0, 1.5);
    edge(&mut b, slab(0.0, 0.0, 7.9 * inch, 2.5 * inch));
    for (y, w) in [(0.55, 27.0), (1.05, 200.0)] {
        let net = if w == mils { A } else { NetId::NONE };
        let at = |x: f64| Point::mm(x * inch, y * inch);
        track(&mut b, net, F, w / 1000.0 * inch, at(1.0), at(4.0));
        track(&mut b, net, B, w / 1000.0 * inch, at(4.0), at(7.0));
        via(&mut b, net, at(4.0), 0.6, 0.254);
        if w == mils {
            let p = |n, x, l| smd(n, at(x), PadShape::Rect, 0.4 * inch, 0.25 * inch, A, l);
            add(&mut b, part("X", Point::ZERO, vec![p("1", 0.8, F), p("2", 7.2, B)]));
        }
    }
    let mut s = Setup {
        laminate: Laminate {
            through: 0.512,
            along: 0.679,
        },
        ..Default::default()
    };
    s.air.ambient_c = AIR;
    s.copper.plating_um = 35.0;
    s.copper.thickness_um.insert("B.Cu".into(), 74.0);
    s.copper.outer = Some(OuterCopper::Finished);
    let (_, h) = run(&b, &driven(s.clone(), amps));
    let y = if mils == 27.0 { 0.55 } else { 1.05 };
    [3.0, 4.0].map(|x| rise_in(&h, &s, h.at(F, Point::mm(x * inch, y * inch)).unwrap() - AIR))
}

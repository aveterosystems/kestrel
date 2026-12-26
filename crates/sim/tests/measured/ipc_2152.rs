//! Straight tracks on the test board of IPC-TM-650 2.5.4.1a, with which IPC-2152 was measured.

use crate::*;

/// Polyimide, 1.78 mm thick, hung by its corners in still air with the tracks level. The rise is that of the
/// resistance over the middle half of the track.
///
/// The standard gives 0.0138 W/in·°C along its polyimide. What it gives through it is not to be had for free, so
/// that is taken from its FR-4, 0.0076.
fn rise(amps: f64, mils: f64, um: f64, up: f64, depth: Option<f64>, air: bool) -> Rise {
    let mut b = board(if depth.is_some() { 3 } else { 1 }, um, 1.778);
    let mut layer = F;
    if let Some(depth) = depth {
        layer = LayerId(1);
        gaps(&mut b, &[depth, 1.778 - depth]);
    }
    edge(&mut b, slab(0.0, 0.0, 365.7, 142.2));
    straight(&mut b, layer, mils * 0.0254, [30.5, 335.3, up], 5.0);
    let mut s = Setup {
        laminate: Laminate {
            through: 0.30,
            along: 0.543,
        },
        ..Default::default()
    };
    s.air.board = Standing::Upright;
    if !air {
        s.air.film = Some([0.0; 2]);
    }
    let (_, h) = run(&b, &driven(s.clone(), amps));
    mean_rise(&h, &s, layer, [106.7, 259.1, up])
}

/// The points measured for the standard, as Adam gives them (SEMI-THERM XX, 2004, figure 5).
#[test]
#[ignore = "slow"]
fn tracks_measured_for_the_standard() {
    let mut t = Table::new("IPC-2152");
    // 132.7 square mils of 2 oz copper make 49 mils.
    let (wide, up) = (132.7 / 2.756, 55.9);
    for (amps, kelvin) in [(4.0, 14.6), (5.0, 22.7), (6.0, 33.0), (7.0, 45.0), (8.5, 66.8)] {
        t.row(
            &format!("48 mil outside, {amps} A"),
            rise(amps, wide, 70.0, up, None, true),
            kelvin,
        );
    }
    for (amps, kelvin) in [(3.0, 13.1), (4.0, 21.5), (5.0, 34.0), (6.0, 49.2), (7.0, 68.4)] {
        t.row(
            &format!("48 mil outside, vacuum, {amps} A"),
            rise(amps, wide, 70.0, up, None, false),
            kelvin,
        );
    }
    for (amps, kelvin) in [(0.68, 5.1), (0.93, 12.0), (1.1, 16.2), (1.26, 21.1)] {
        t.row(
            &format!("3.7 mil inside, {amps} A"),
            rise(amps, 10.2 / 2.756, 70.0, 71.1, Some(0.889), true),
            kelvin,
        );
    }
    t.finish();
}

/// The charts for outer tracks, by the equation that Brooks and Adam fitted to them.
#[test]
#[ignore = "slow"]
fn charts_for_outer_tracks() {
    let mut t = Table::new("IPC-2152 charts");
    for (ounces, mils) in [(2.0, 20.0), (2.0, 100.0), (3.0, 200.0)] {
        for kelvin in [10.0, 30.0, 60.0] {
            let um = 35.0 * ounces;
            // 215.3 · I² · W^-1.15 · Th^-1, in mils.
            let amps = (kelvin / 215.3 * f64::powf(mils, 1.15) * um / 25.4f64).sqrt();
            t.row(
                &format!("{mils} mil, {ounces} oz, {amps:.1} A"),
                rise(amps, mils, um, 71.1, None, true),
                kelvin,
            );
        }
    }
    t.finish();
}

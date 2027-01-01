//! The field over currents that the solver found itself, against wires whose field is exact.

use std::f64::consts::PI;

use super::currents::Currents;
use super::moment::{cross, length};
use super::network::End;
use super::tests::{Drawn, TOUCHING};
use crate::emissions::{decibels, field_at};
use crate::small_boards::slab;

/// A strip of 0.4 mm over a wide plane, joined to it by vias at both ends.
fn strip_over_plane(length: f64, height: f64, room: f64, side: f64) -> Currents {
    let half = 0.2;
    let plate = slab(length / 2.0 - 1.0, -half, length / 2.0 + 1.0, half);
    let mut drawn = Drawn::new(&[0.0, height], plate, [-room, -room, length + room, room], TOUCHING);
    let cut = [
        slab(-half, -half, length / 2.0 - 0.4, half),
        slab(length / 2.0 + 0.4, -half, length + half, half),
    ];
    let strip = drawn.copper(0, cut.into());
    let plane = drawn.copper(1, vec![slab(-room, -room, length + room, room)]);
    drawn.seat(
        strip,
        slab(length / 2.0 - 1.0, -half, length / 2.0 - 0.4, half),
        End::Enters,
    );
    drawn.seat(
        strip,
        slab(length / 2.0 + 0.4, -half, length / 2.0 + 1.0, half),
        End::Driven,
    );
    drawn.bar(0.0, 0.0, 0.15, [strip, plane]);
    drawn.bar(length, 0.0, 0.15, [strip, plane]);
    drawn.solved(side).1
}

/// The field of a straight piece of wire, exact (J. D. Hanson and S. P. Hirshman, "Compact expressions for the
/// Biot-Savart fields of a filamentary segment", Physics of Plasmas 9, 2002).
fn piece(from: [f64; 3], to: [f64; 3], at: [f64; 3]) -> [f64; 3] {
    let away = [from, to].map(|end| [0, 1, 2].map(|k| at[k] - end[k]));
    let far = away.map(length);
    let along: f64 = (0..3).map(|k| away[0][k] * away[1][k]).sum();
    let by = (far[0] + far[1]) / (4.0 * PI * far[0] * far[1] * (far[0] * far[1] + along));
    cross(away[0], away[1]).map(|v| v * by)
}

/// The most the field of a strip `long` millimetres, 1.5 mm over a plane that reaches `room` millimetres past it, is off
/// that of the wires at each height over it, in dB.
///
/// Over an endless plane the current in it is worth the image of the strip and the vias below it, so the four wires of
/// an upright rectangle have the field exactly.
fn off_the_wires(long: f64, room: f64, side: f64) -> Vec<f64> {
    let height = 1.5;
    let currents = strip_over_plane(long, height, room, side);
    let [deep, far] = [2.0 * height * 1e-3, long * 1e-3];
    let corners = [[0.0, 0.0, 0.0], [far, 0.0, 0.0], [far, 0.0, deep], [0.0, 0.0, deep]];
    let off = |[x, y, up]: [f64; 3]| {
        let at = [x * 1e-3, y * 1e-3, -up * 1e-3];
        let mut exact = [0.0; 3];
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            exact.iter_mut().zip(piece(*a, *b, at)).for_each(|(e, p)| *e += p);
        }
        decibels(field_at(&currents, at[2], [x * 1e6, y * 1e6])) - decibels(length(exact))
    };
    let half = long / 2.0;
    let places = [
        [half, 0.0],
        [half / 2.0, 0.0],
        [half, 2.0],
        [half, 4.0],
        [0.0, 0.0],
        [long + 2.0, 1.0],
    ];
    let worst = |up: f64| places.iter().map(|[x, y]| off([*x, *y, up]).abs()).fold(0.0, f64::max);
    [1.0, 2.0, 5.0, 10.0].map(worst).into()
}

#[test]
fn over_a_strip_and_its_return_the_field_is_that_of_the_wires() {
    let wide = off_the_wires(20.0, 30.0, 0.2);
    println!("strip over a plane, 1, 2, 5 and 10 mm up: {wide:.2?} dB");
    assert!(wide.iter().all(|off| *off < 0.15), "{wide:?}");
}

/// Copper is looked at as far past a loop as that is long, and no less than 5 mm. What the rest would add over a board
/// whose plane goes on, at up to twice that far off, which is as high as the field is worked out.
#[test]
fn a_plane_that_is_cut_short_takes_little_of_the_field_away_low_down() {
    for (long, room) in [(5.0, 5.0), (20.0, 20.0)] {
        let short = off_the_wires(long, room, 0.1);
        println!("a strip of {long} mm with the plane cut {room} mm past it, 1, 2, 5, 10 mm up: {short:.2?} dB");
        assert!(short[1] < 0.75 && short[3] < 2.5, "{short:?}");
    }
}

/// Far away the field is that of the moment alone, H = (3 (m·n) n − m) / (4π r³) (Jackson §5.6). The return spreads
/// sideways in the plane by much more than the strip is high over it, so it takes a while to get there: what is left
/// falls by half each time the distance doubles.
#[test]
fn far_away_the_field_is_that_of_the_moment() {
    let currents = strip_over_plane(10.0, 1.5, 9.0, 0.2);
    let moment = currents.moment();
    assert!(
        (length(moment) / 15e-6 - 1.0).abs() < 0.01,
        "10 mm times 1.5 mm: {moment:?}"
    );
    let worst = |far: f64| {
        let ways: [[f64; 3]; 4] = [[0.0, 0.0, -1.0], [0.6, 0.0, -0.8], [0.0, 0.6, -0.8], [0.48, 0.36, -0.8]];
        let off = ways.map(|way| {
            let along: f64 = moment.iter().zip(way).map(|(m, w)| m * w).sum();
            let dipole = [0, 1, 2].map(|k| 3.0 * along * way[k] - moment[k]);
            let dipole = length(dipole) / (4.0 * PI * far.powi(3));
            let place = [(way[0] * far + 5e-3) * 1e9, way[1] * far * 1e9];
            let found = field_at(&currents, way[2] * far + 0.75e-3, place);
            decibels(found) - decibels(dipole)
        });
        off.iter().fold(0.0f64, |m, o| m.max(o.abs()))
    };
    let off = [0.06, 0.12, 0.24, 0.48, 0.96].map(worst);
    println!("against the dipole from 60 mm to 960 mm: {off:.2?} dB");
    assert!(
        off[4] < 0.15 && off.array_windows().all(|[a, b]| *b < 0.7 * a),
        "{off:?}"
    );
}

/// What gets round a plane that is cut short is all there is under it: a strip's field there is far weaker
/// than over it, and weaker still where the plane goes on. So a figure under a plane is the most it can be.
#[test]
fn under_a_plane_the_field_is_no_more_than_found() {
    let less = |room: f64| {
        let currents = strip_over_plane(20.0, 1.5, room, 0.2);
        let at = |depth: f64| decibels(field_at(&currents, depth * 1e-3, [10e6, 0.0]));
        [2.0, 5.0, 10.0].map(|off| at(-off) - at(1.5 + off))
    };
    let all = [5.0, 9.0, 30.0].map(less);
    println!("under the plane 2, 5 and 10 mm off, less than over it: {all:.1?} dB");
    assert!(
        all.array_windows().all(|[a, b]| (0..3).all(|k| b[k] > a[k])) && all[0][0] > 20.0,
        "{all:?}"
    );
}

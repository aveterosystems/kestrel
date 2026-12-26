//! The voltage between planes, against laws that the true field obeys. It rests on none of the figures for the loss.

use std::f64::consts::PI;

use super::tests::{AROUND, ONE, PAIR, space, stack};
use super::*;
use crate::impedance::MAGNETIC;

fn fields(planes: &Planes, hertz: f64, drive: &[f64]) -> Vec<Field> {
    let lines = Lines {
        drive,
        ohms: planes.coaxial(),
    };
    Field::between(planes, hertz.into(), &lines, &Store::default()).unwrap()
}

fn round(at: [f64; 2], radius: f64, count: usize) -> impl Iterator<Item = (f64, [f64; 2])> {
    (0..count).map(move |i| {
        let angle = 2.0 * PI * i as f64 / count as f64;
        (angle, [at[0] + radius * angle.cos(), at[1] + radius * angle.sin()])
    })
}

/// The power that runs out through a wide circle, in watts for one volt.
fn runs_out(field: &Field, height: f64, hertz: f64, radius: f64) -> f64 {
    let speed = 2.0 * PI * hertz * MAGNETIC;
    let step = 1e-6;
    let at = |angle: f64, r: f64| field.volts([r * angle.cos(), r * angle.sin()]).unwrap();
    let count = 180;
    let each = (0..count).map(|i| {
        let angle = 2.0 * PI * i as f64 / count as f64;
        let slope = (at(angle, radius + step) - at(angle, radius - step)) / (2.0 * step);
        // S = −½ Re(E·H*), with H = ∂E/∂r / jωμ, over the height and the length of the circle.
        let magnetic = slope / (J * speed) / height;
        -(at(angle, radius) * magnetic.conj()).re / 2.0
    });
    each.sum::<f64>() * 2.0 * PI * radius / count as f64
}

#[test]
fn the_power_that_runs_out_is_the_power_that_is_lost() {
    let grounds = &[(1.0, 0.0), (-0.7, 1.2)];
    for (planes, drive) in [
        (space(0.5, ONE, &[]), &[1.0][..]),
        (space(0.2, ONE, grounds), &[1.0]),
        (space(0.5, PAIR, grounds), &[1.0, -1.0]),
    ] {
        for hertz in [1e9, 5e9, 20e9] {
            let ohms = planes.coaxial();
            let lines = Lines { drive, ohms };
            let lost = Scattering::new(&planes, hertz.into(), &lines, &Store::default())
                .unwrap()
                .lost();
            let into = drive.len() as f64 / ohms[0] / 2.0;
            let field = &fields(&planes, hertz, drive)[0];
            let out = runs_out(field, planes.gaps[0].height, hertz, 8e-3) / into;
            assert!((out / lost - 1.0).abs() < 0.01, "{hertz}: {out} for {lost}");
        }
    }
}

#[test]
fn the_voltage_at_an_opening_is_what_faraday_says() {
    // Up the barrel, out across one opening, down between the planes and back across the other: the volts round this
    // way are those that the flux inside it makes. The flux is that of the current in the barrel, while that is slow.
    let planes = space(0.5, ONE, &[]);
    let (hertz, inner, outer) = (1e6, 0.15e-3_f64, 0.45e-3);
    let lines = Lines {
        drive: &[1.0],
        ohms: planes.coaxial(),
    };
    let scattering = Scattering::new(&planes, hertz.into(), &lines, &Store::default()).unwrap();
    let volts = |end: usize| scattering.volts[end] / lines.ohms[0].sqrt();
    // What goes in less what comes back, over the impedance.
    let current = (Number::from(2.0) - volts(0)) / lines.ohms[0];
    let flux = current * MAGNETIC * planes.gaps[0].height * (outer / inner).ln() / (2.0 * PI);
    let wanted = volts(1) - volts(0) + J * 2.0 * PI * hertz * flux;
    let field = &fields(&planes, hertz, &[1.0])[0];
    let found = field.volts([outer, 0.0]).unwrap();
    assert!((found / wanted - Number::ONE).norm() < 1e-3, "{found} for {wanted}");
}

#[test]
fn there_is_no_voltage_where_a_via_joins_the_planes() {
    let planes = stack(&[0.2, 0.7], ONE, AROUND, &[Meets::Joined; 3]);
    for field in fields(&planes, 5e9, &[1.0]) {
        let most = |radius: f64| {
            let volts = round([1e-3, 0.0], radius, 24).map(|(_, at)| field.volts(at).unwrap().norm());
            volts.fold(0.0, f64::max)
        };
        // Just outside its metal, and the least way from it to the opening of the signal.
        let (there, near) = (most(0.150_1e-3), most(0.5e-3));
        assert!(there < 0.01 * near, "{there} of {near}");
        assert!(field.volts([1e-3, 0.1e-3]).is_none() && field.volts([0.3e-3, 0.0]).is_none());
    }
}

#[test]
fn waves_come_back_from_the_end_of_the_planes() {
    let mut planes = space(0.5, ONE, &[(0.8, 0.9)]);
    planes.end = Some(End {
        at: [3e-3, 0.0],
        angle: PI / 2.0,
    });
    let field = &fields(&planes, 5e9, &[1.0])[0];
    // No current flows out there, so the voltage has no slope across the end.
    for y in [-2e-3, 0.0, 1.5e-3] {
        let volts = |x: f64| field.volts([x, y]).unwrap();
        let slope = |x: f64| ((volts(x) - volts(x - 1e-6)) / 1e-6).norm();
        assert!(slope(3e-3 - 1e-9) < 2e-3 * slope(1.5e-3), "{y}");
    }
    assert!(field.volts([3.1e-3, 0.0]).is_none());
}

#[test]
fn many_places_at_once_are_the_same_as_one_by_one() {
    let mut planes = space(0.5, PAIR, &[(1.0, 0.3), (-9.0, 14.0)]);
    planes.end = Some(End {
        at: [6e-3, 0.0],
        angle: 1.5,
    });
    let at = |i: usize| [(i % 40) as f64 * 5e-4 - 1e-2, (i / 40) as f64 * 5e-4 - 1e-2];
    // As quick as the quickest part of an edge of 25 ps.
    for hertz in [1e8, 5e9, 50e9] {
        let field = &fields(&planes, hertz, &[1.0, -1.0])[0];
        for (i, found) in field.many_volts(1.5e-2, 1600, at).into_iter().enumerate() {
            let wanted = field.volts(at(i));
            assert_eq!(found.is_some(), wanted.is_some());
            let (found, wanted) = (found.unwrap_or_default(), wanted.unwrap_or_default());
            assert!((found - wanted).norm() < 1e-5, "{hertz}: {found} for {wanted}");
        }
    }
}

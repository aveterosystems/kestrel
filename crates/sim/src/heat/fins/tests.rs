//! Sinks that were measured, heated evenly from below.

use super::*;

fn sink([length, width, height, base]: [f64; 4], fins: u32, thick: f64, emissivity: f64) -> PlateFins {
    PlateFins {
        length,
        width,
        height,
        base,
        fins,
        fin_thickness: thick,
        emissivity,
        ..PlateFins::default()
    }
}

/// Kelvin above the air at which a sink gives off so many watts.
fn rise(p: &PlateFins, air: &Air, held: Held, watts: f64) -> f64 {
    let (mut cool, mut hot) = (0.0, 500.0);
    for _ in 0..50 {
        let mid = (cool + hot) / 2.0;
        if given_off(p, air, held, mid, None) * mid < watts {
            cool = mid
        } else {
            hot = mid
        }
    }
    (cool + hot) / 2.0
}

fn air(ambient_c: f64, speed: f64) -> Air {
    Air {
        ambient_c,
        speed,
        ..Air::default()
    }
}

/// Prints each case and gives by how much the coolest and the hottest are off, as shares.
fn compared(name: &str, cases: impl Iterator<Item = (f64, f64)>) -> [f64; 2] {
    let off: Vec<f64> = cases
        .map(|(measured, ours)| {
            println!(
                "{name}: {measured:.1} K, {ours:.1} K, {:+.0} %",
                (ours / measured - 1.0) * 100.0
            );
            ours / measured - 1.0
        })
        .collect();
    [
        off.iter().copied().fold(f64::MAX, f64::min),
        off.iter().copied().fold(f64::MIN, f64::max),
    ]
}

/// Mostafavi, thesis etd7580, Simon Fraser University, appendix 1: watts, air and base in °C. The emissivity is that of
/// his own sums. He does not say how thick the base is, so its edge is left out. He states 8 % for the heat and 2 °C for the
/// temperatures. The widest gap comes out too warm throughout, most of all where the rise is only 10 K.
#[test]
fn upright_sinks_in_still_air() {
    type Runs<'a> = (f64, u32, f64, &'a [[f64; 3]]);
    let all: [Runs; 5] = [
        (
            9.5,
            8,
            25.0,
            &[
                [16.3, 21.0, 41.4],
                [25.8, 21.0, 49.6],
                [36.9, 21.0, 60.2],
                [43.6, 20.0, 68.2],
                [51.2, 20.0, 73.6],
            ],
        ),
        (
            9.5,
            8,
            10.0,
            &[
                [16.4, 21.0, 48.6],
                [25.6, 20.0, 61.0],
                [37.0, 21.0, 75.0],
                [43.6, 20.0, 84.4],
                [50.5, 19.5, 91.6],
            ],
        ),
        (
            9.5,
            8,
            17.0,
            &[
                [16.4, 21.0, 45.0],
                [25.5, 21.0, 51.0],
                [36.9, 21.0, 67.2],
                [50.3, 21.0, 80.2],
            ],
        ),
        (
            14.0,
            6,
            17.0,
            &[
                [9.2, 21.0, 31.6],
                [16.4, 21.0, 41.0],
                [25.5, 20.0, 53.0],
                [36.9, 20.0, 65.2],
                [50.3, 20.0, 80.2],
            ],
        ),
        (
            6.0,
            12,
            17.0,
            &[
                [16.4, 21.0, 46.6],
                [25.5, 20.0, 64.0],
                [36.9, 20.0, 75.2],
                [43.6, 20.0, 82.6],
                [50.3, 20.0, 89.2],
            ],
        ),
    ];
    let cases = all.iter().flat_map(|&(gap, fins, high, runs)| {
        let count = f64::from(fins);
        let p = sink([305.0, count * 2.5 + (count - 1.0) * gap, high, 0.0], fins, 2.5, 0.75);
        runs.iter()
            .map(move |&[watts, room, base]| (base - room, rise(&p, &air(room, 0.0), Held::Upright, watts)))
    });
    let [cool, hot] = compared("Mostafavi", cases);
    assert!(cool > -0.11 && hot < 0.59, "{cool} {hot}");
}

/// Kirinčić, Fadiga and Delač, Thermo 5 (2025) 57: bare aluminium, 9.22 W. They give no emissivity.
#[test]
fn an_upright_sink_of_bare_metal() {
    let p = sink([100.0, 123.0, 36.0, 6.0], 11, 3.0, PlateFins::BARE);
    let one = (20.98, rise(&p, &air(29.02, 0.0), Held::Upright, 9.22));
    let [cool, hot] = compared("Kirinčić", [one].into_iter());
    assert!(cool > -0.10 && hot < 0.10);
}

/// İnci and Bayer, J. of Thermal Science and Technology 39 (2019) 151: 150 W into a sink on the floor of a tunnel of
/// 600 x 400 mm, so that the air can go round it. The hottest spot of the base, read off their figure 10 for 3 m/s, and
/// as written in figure 13 for 7. Fins 2 mm apart in slow wind come out much too warm: air that leaves by the open tops
/// has cooled them on its way, and the balance does not know of it.
#[test]
fn sinks_in_open_wind() {
    let measured = [(15, 3.0, 135.0), (20, 3.0, 116.7), (25, 3.0, 118.7), (25, 7.0, 77.9)];
    let cases = measured.iter().map(|&(fins, speed, celsius)| {
        let p = sink([100.0, 100.0, 30.0, 10.0], fins, 2.0, 0.2);
        (celsius - 25.0, rise(&p, &air(25.0, speed), Held::FinsUp, 150.0))
    });
    let [cool, hot] = compared("İnci and Bayer", cases);
    assert!(cool > -0.10 && hot < 0.52, "{cool} {hot}");
}

/// Heat from under all of a base goes straight through it. From a spot on thick metal it spreads as on an endless block,
/// whose middle is 1 / (π k r) warmer for each watt (Carslaw and Jaeger, 8.2).
#[test]
fn heat_spreads_in_the_base() {
    use std::f64::consts::PI;
    let p = sink([100.0, 100.0, 60.0, 50.0], 10, 1.0, PlateFins::BARE);
    let straight = 0.05 / (METAL * 0.01);
    assert!((spreading(&p, 0.01, 1.0) / straight - 1.0).abs() < 1e-9);
    let r: f64 = 0.5e-3;
    assert!((spreading(&p, PI * r * r, 1.0) * PI * METAL * r - 1.0).abs() < 0.02);
}

/// Without radiation and with the film given, a sink of short fins is its area times that film.
#[test]
fn a_given_film_covers_every_face() {
    let p = sink([50.0, 40.0, 3.0, 2.0], 5, 2.0, 0.0);
    let m2 = 4.0 * 7.5e-3 * 0.05 + 2.0 * 5.0 * 1e-3 * 0.05 + 5.0 * 2e-3 * 0.05;
    let got = given_off(&p, &Air::default(), Held::FinsUp, 30.0, Some(10.0));
    assert!((got / (10.0 * m2) - 1.0).abs() < 1e-3, "{got}");
}

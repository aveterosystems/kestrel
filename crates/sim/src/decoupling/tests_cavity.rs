//! The cavity of two planes against its exact resonances, a measured board, and a measured post between plates.

use std::f64::consts::PI;

use super::cavity::{Cavity, Port};

/// M. Xu, Y. Ji, T. H. Hubing, T. P. Van Doren and J. L. Drewniak, "Development of a closed-form expression for the
/// input impedance of power-ground plane structures", IEEE EMC Symposium 2000: a board of 15 by 10 cm, 55 mil thick,
/// εr 4.3, with an effective loss tangent of 0.01, fed at (4 cm, 5 cm) by a probe of 10 mil radius.
fn xu_board() -> (Cavity, Port) {
    let cavity = Cavity {
        a: 0.15,
        b: 0.10,
        d: 55.0 * 25.4e-6,
        permittivity: 4.3,
        loss_tangent: 0.01,
        conductivity: f64::INFINITY,
    };
    let port = Port {
        x: 0.04,
        y: 0.05,
        side: PI.sqrt() * 10.0 * 25.4e-6,
    };
    (cavity, port)
}

/// The first frequency between `low` and `high` where the reactance goes from below zero to above it.
fn series_resonance(cavity: &Cavity, port: &Port, count: usize, [mut low, mut high]: [f64; 2]) -> f64 {
    let reactance = |f: f64| cavity.summed(port, port, &[f], [count; 2], [count; 2])[0].im;
    for _ in 0..60 {
        let mid = (low * high).sqrt();
        if reactance(mid) < 0.0 { low = mid } else { high = mid }
    }
    low
}

#[test]
fn the_planes_resonate_where_the_formula_says() {
    let (cavity, _) = xu_board();
    let speed = 299_792_458.0 / 4.3f64.sqrt();
    let found = cavity.resonances(1.5e9);
    let mut exact = vec![];
    for (m, n) in [
        (1, 0),
        (0, 1),
        (1, 1),
        (2, 0),
        (2, 1),
        (0, 2),
        (1, 2),
        (3, 0),
        (2, 2),
        (3, 1),
    ] {
        exact.push(speed / 2.0 * ((m as f64 / 0.15).powi(2) + (n as f64 / 0.10).powi(2)).sqrt());
    }
    exact.sort_by(f64::total_cmp);
    exact.retain(|f| *f < 1.5e9);
    assert_eq!(found.len(), exact.len());
    for (f, e) in found.iter().zip(&exact) {
        assert!((f / e - 1.0).abs() < 1e-12, "{f} against {e}");
    }
    assert!((cavity.first_resonance() / exact[0] - 1.0).abs() < 1e-12);
    // Xu and others give 483 MHz for the first, rounded from a speed of light they don't give.
    assert!((exact[0] / 483e6 - 1.0).abs() < 0.005, "{}", exact[0]);
}

/// Without loss the impedance at a port grows without end at each resonance whose mode the port sees.
#[test]
fn the_impedance_peaks_at_each_resonance() {
    let (mut cavity, port) = xu_board();
    cavity.loss_tangent = 1e-6;
    let speed = 299_792_458.0 / 4.3f64.sqrt();
    for (m, n) in [(1, 0), (2, 0), (1, 2), (3, 0), (2, 2)] {
        let (kx, ky) = (m as f64 * PI / cavity.a, n as f64 * PI / cavity.b);
        assert!(
            ((kx * port.x).cos() * (ky * port.y).cos()).abs() > 0.1,
            "the port sees ({m}, {n})"
        );
        let f = speed / 2.0 * ((m as f64 / cavity.a).powi(2) + (n as f64 / cavity.b).powi(2)).sqrt();
        let near = |share: f64| cavity.impedance(&port, &port, &[f * share], 1.0)[0].norm();
        assert!(
            near(1.0) > 50.0 * near(0.97) && near(1.0) > 50.0 * near(1.03),
            "{f}: {}",
            near(1.0)
        );
    }
}

/// Table 1 of Xu and others: the first series resonance with 10, 30, 300 and 1000 modes along each side, and the
/// measured one. Ours counts modes from 0 to the number, which the paper doesn't say.
#[test]
#[ignore = "slow"]
fn the_series_resonance_converges_as_published() {
    let (cavity, port) = xu_board();
    for (count, published) in [(10, 268e6), (30, 233e6), (300, 191e6), (1000, 189e6)] {
        let found = series_resonance(&cavity, &port, count, [50e6, 450e6]);
        println!("{count} modes: {:.1} MHz against {:.0}", found / 1e6, published / 1e6);
        assert!((found / published - 1.0).abs() < 0.03, "{count}: {found}");
    }
    let usual = |fineness: f64| -> f64 {
        let f = |f: f64| cavity.impedance(&port, &port, &[f], fineness)[0].im;
        let [mut low, mut high]: [f64; 2] = [50e6, 450e6];
        for _ in 0..60 {
            let mid = (low * high).sqrt();
            if f(mid) < 0.0 { low = mid } else { high = mid }
        }
        low
    };
    let (once, twice) = (usual(1.0), usual(2.0));
    println!(
        "usual modes {:.2} MHz, twice as many {:.2} MHz, measured 198",
        once / 1e6,
        twice / 1e6
    );
    assert!((once / twice - 1.0).abs() < 0.01);
    assert!((once / 198e6 - 1.0).abs() < 0.06);
}

/// The sum split in two gives what `tests/cavity.py` gets by summing directly, without the crate.
#[test]
fn the_split_sum_is_the_plain_one() {
    let (cavity, port) = xu_board();
    let printed: [(f64, [f64; 2], f64, f64); 10] = [
        (1000000.0, [0.04, 0.05], 3.892823075528e+00, -3.892724766536e+02),
        (1000000.0, [0.11, 0.03], 3.892823075391e+00, -3.892838818930e+02),
        (100000000.0, [0.04, 0.05], 3.900606326874e-02, -2.902257867510e+00),
        (100000000.0, [0.11, 0.03], 3.885712659977e-02, -4.057063354522e+00),
        (200000000.0, [0.04, 0.05], 2.027803365649e-02, 8.807313498064e-02),
        (200000000.0, [0.11, 0.03], 1.870516054543e-02, -2.324167025075e+00),
        (480000000.0, [0.04, 0.05], 4.442171975206e+01, 3.867463315421e+01),
        (480000000.0, [0.11, 0.03], -4.440462140886e+01, -3.625305821739e+01),
        (900000000.0, [0.04, 0.05], 2.706202944472e-02, 7.313680031808e+00),
        (900000000.0, [0.11, 0.03], -3.148564300582e-04, 2.048559917034e-02),
    ];
    for (f, [x, y], re, im) in printed {
        let other = Port { x, y, ..port };
        let found = cavity.summed(&port, &other, &[f], [300; 2], [300; 2])[0];
        let truth = complex_bessel::Complex::new(re, im);
        assert!(
            (found - truth).norm() < 1e-9 * truth.norm(),
            "{f}: {found} against {truth}"
        );
    }
}

/// Twice as many modes as usual move the impedance by little, from 10 kHz to 1 GHz.
#[test]
fn twice_the_modes_change_little() {
    let (cavity, port) = xu_board();
    let hertz: Vec<f64> = (0..=20).map(|n| 1e4 * 10f64.powf(n as f64 * 0.25)).collect();
    let once = cavity.impedance(&port, &port, &hertz, 1.0);
    let twice = cavity.impedance(&port, &port, &hertz, 2.0);
    let worst = once
        .iter()
        .zip(&twice)
        .map(|(a, b)| (a - b).norm() / b.norm())
        .fold(0.0, f64::max);
    println!("most moved: {:.3} %", worst * 100.0);
    assert!(worst < 0.01, "{worst}");
}

/// J. Fan and others, "Quantifying decoupling capacitor location", IEEE EMC Symposium 2000, table 1: the loop from a
/// probe to a post that shorts two plates of 165 by 110 mm, 60 mil apart, at four distances. The posts are taken with
/// a radius of 0.25 mm, as for the switching-loop solver, since the paper doesn't give it.
#[test]
fn a_post_between_plates_has_the_measured_inductance() {
    let cavity = Cavity {
        a: 0.165,
        b: 0.110,
        d: 1.524e-3,
        permittivity: 4.5,
        loss_tangent: 0.0,
        conductivity: f64::INFINITY,
    };
    let side = PI.sqrt() * 0.25e-3;
    let post = Port {
        x: 0.110,
        y: 0.055,
        side,
    };
    let loop_of = |mutual: f64| 1.80 + 1.59 - 2.0 * mutual;
    let mut worst: f64 = 0.0;
    for (apart, measured) in [
        (2.5e-3, loop_of(0.997)),
        (10e-3, loop_of(0.522)),
        (25e-3, loop_of(0.162)),
        (50e-3, loop_of(0.0)),
    ] {
        let probe = Port {
            x: 0.110 - apart,
            y: 0.055,
            side,
        };
        let f = [1e6];
        let z = |a: &Port, b: &Port| cavity.impedance(a, b, &f, 1.0)[0];
        let shorted = z(&probe, &probe) - z(&probe, &post).powi(2) / z(&post, &post);
        let found = shorted.im / (2.0 * PI * f[0]) * 1e9;
        println!("{:.1} mm: {found:.3} nH against {measured:.3}", apart * 1e3);
        worst = worst.max((found / measured - 1.0).abs());
    }
    assert!(worst < 0.12, "{worst}");
}

/// Most of the gap to Xu and others' table at many modes is the port: with a square of side r rather than ours of the
/// same area as the probe, 300 modes give their 191 MHz. At 1000 modes 1.5 % is left, which we can't explain.
#[test]
fn a_smaller_port_gives_the_published_series_resonance() {
    let (cavity, port) = xu_board();
    let narrow = Port {
        side: 10.0 * 25.4e-6,
        ..port
    };
    let [many, more] = [300, 1000].map(|n| series_resonance(&cavity, &narrow, n, [50e6, 450e6]));
    assert!((many / 191e6 - 1.0).abs() < 0.005, "{many}");
    assert!((more / 189e6 - 1.0).abs() < 0.02, "{more}");
}

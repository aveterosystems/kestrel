//! The estimates against exact answers and published figures.

use std::f64::consts::PI;

use rustfft::{FftPlanner, num_complex::Complex64};

use super::*;

/// The harmonics of a sampled trapezoid, by the fast Fourier transform, are those of the formula, and none is above
/// the envelope.
#[test]
fn the_harmonics_of_a_trapezoid_are_those_of_its_samples() {
    let wave = Waveform {
        hertz: 1e6,
        rise: 8e-9,
        duty: 0.3,
        amps: 2.0,
    };
    let count = 1 << 16;
    let period = 1.0 / wave.hertz;
    let (ramp, high) = (wave.ramp(), wave.duty * period);
    // Rising from 0 to 1 over the ramp, halfway at the start of the period, so that it is high for `high` between the
    // halfway points.
    let at = |t: f64| {
        let up = ((t + ramp / 2.0) / ramp).clamp(0.0, 1.0);
        let down = ((t - high + ramp / 2.0) / ramp).clamp(0.0, 1.0);
        wave.amps * (up - down)
    };
    let mut samples: Vec<Complex64> = (0..count)
        .map(|k| {
            let t = k as f64 / count as f64 * period;
            // The ramp at the start of the period wraps round to its end.
            let t = if t > period - ramp { t - period } else { t };
            Complex64::new(at(t), 0.0)
        })
        .collect();
    FftPlanner::new().plan_fft_forward(count).process(&mut samples);
    for n in 1..400u32 {
        let sampled = 2.0 * samples[n as usize].norm() / count as f64;
        let formula = wave.harmonic(n);
        assert!(
            (sampled - formula).abs() < 1e-4 * wave.amps,
            "harmonic {n}: {sampled} against {formula}"
        );
        let hertz = f64::from(n) * wave.hertz;
        assert!(
            formula <= wave.envelope(hertz) * (1.0 + 1e-9),
            "harmonic {n} over the envelope"
        );
    }
    // Paul's corners: 1/(πτ) and 1/(πτr).
    let [first, second] = wave.corners();
    assert!((first - 1.0 / (PI * 0.3e-6)).abs() < 1e-3 && (second - 1.0 / (PI * 10e-9)).abs() < 1e-3);
}

/// Far away the loop's field is the textbook's 1.316·10⁻¹⁴ f² A I / r, and the wire's 6.28·10⁻⁷ f L I / r.
#[test]
fn far_away_the_fields_are_those_of_the_books() {
    let (hertz, metres) = (1e9, 1000.0);
    let looped = loop_field(hertz, 1e-4, 1.0, metres) / (hertz * hertz * 1e-4 / metres);
    let wired = wire_field(hertz, 0.01, 1.0, metres) / (hertz * 0.01 / metres);
    assert!((looped / 1.316e-14 - 1.0).abs() < 1e-3, "{looped}");
    assert!((wired / 6.283e-7 - 1.0).abs() < 1e-3, "{wired}");
}

/// A square loop cut into many short pieces, each with the exact field of a short current (Balanis §4.2), added at a
/// point broadside: at 3 m from 30 MHz up, near and far, as long as the loop is small.
#[test]
fn a_small_loop_has_the_field_of_its_pieces_added() {
    let side = 0.01;
    for hertz in [30e6, 100e6, 1e9] {
        let added = pieces(side, hertz, 3.0);
        let formula = loop_field(hertz, side * side, 1.0, 3.0);
        assert!(
            (added / formula - 1.0).abs() < 2e-3,
            "{hertz} Hz: {added} against {formula}"
        );
    }
    // Nearer than a wavelength the field is stronger than the far-field formula: by 1.1 dB at 30 MHz and 3 m.
    let near = loop_field(30e6, 1e-4, 1.0, 3.0) / (1.316e-14 * 30e6 * 30e6 * 1e-4 / 3.0);
    assert!(
        (decibels(near) - decibels(1.0) - 1.08).abs() < 0.05,
        "{}",
        decibels(near) - 120.0
    );
}

/// With the same current all round, a loop a tenth of a wavelength across has 0.14 dB less than the formula, and one a
/// quarter 0.9 dB less. So what NEC-2 finds over that is the current not being the same all round.
#[test]
fn a_loop_with_the_same_current_all_round_stays_small_for_long() {
    let side = 0.1;
    let off = |hertz: f64| decibels(loop_field(hertz, side * side, 1.0, 3.0)) - decibels(pieces(side, hertz, 3.0));
    let [tenth, quarter] = [0.1, 0.25].map(|share| off(share * LIGHT / side));
    assert!(
        (tenth - 0.14).abs() < 0.01 && (quarter - 0.91).abs() < 0.01,
        "{tenth}, {quarter} dB"
    );
}

/// H. W. Ott, *Electromagnetic Compatibility Engineering*, 2009, §12.2: a metre of cable may carry only about 5 µA of
/// common-mode current at 48 MHz to meet FCC Class B.
#[test]
fn a_metre_of_cable_may_carry_five_microamperes() {
    let limit = Limit {
        standard: Standard::Fcc15,
        class: Class::B,
        metres: 3.0,
    };
    let amps = cable_allowed(1.0, 48e6, &limit).unwrap();
    assert!((amps / 5e-6 - 1.0).abs() < 0.06, "{amps}");
    assert_eq!(cable_allowed(2.0, 48e6, &limit), None, "a quarter wavelength is 1.56 m");
}

#[test]
fn limits_are_those_of_the_tables() {
    let limit = |standard, class, metres| Limit {
        standard,
        class,
        metres,
    };
    let b = limit(Standard::Cispr32, Class::B, 10.0);
    assert_eq!(
        [b.at(30e6), b.at(230e6), b.at(231e6), b.at(1e9)],
        [30.0, 30.0, 37.0, 37.0].map(Some)
    );
    assert_eq!((b.at(29e6), b.at(1.1e9)), (None, None));
    assert_eq!(limit(Standard::Cispr32, Class::A, 3.0).at(500e6), Some(57.0));
    let fcc = limit(Standard::Fcc15, Class::B, 3.0);
    assert_eq!(fcc.at(100e6), Some(43.52));
    // 210 µV/m at 10 m is 46.4 dBµV/m, and 10.5 dB more at 3 m.
    let near = limit(Standard::Fcc15, Class::A, 3.0).at(500e6).unwrap();
    assert!((near - 46.44 - 20.0 * (10f64 / 3.0).log10()).abs() < 1e-9);
}

/// A loop over its limit is judged at its worst harmonic, and only where it is small.
#[test]
fn the_worst_harmonic_is_found_where_the_loop_is_small() {
    let wave = Waveform {
        hertz: 2e6,
        rise: 2e-9,
        duty: 0.5,
        amps: 1.0,
    };
    let limit = Limit {
        standard: Standard::Cispr32,
        class: Class::B,
        metres: 3.0,
    };
    let spectrum = loop_spectrum(1e-4, 0.01, &wave, &limit);
    let worst = spectrum.worst.unwrap();
    // Past both corners the field holds level, so the worst is between the second corner, 127 MHz, and the top of the
    // band where the limit is lowest.
    assert!((127e6..=230e6).contains(&worst.hertz), "{}", worst.hertz);
    let field = decibels(FLOOR * loop_field(230e6, 1e-4, wave.envelope(230e6), 3.0));
    assert!((worst.margin - (40.0 - field)).abs() < 0.05);
    assert!(spectrum.field[0].is_finite() && spectrum.hertz.len() == 400);
    let large = loop_spectrum(1e-4, 0.2, &wave, &limit);
    assert!(large.worst.unwrap().hertz <= large.small_below);
    assert_eq!(
        loop_spectrum(1e-4, 0.5, &wave, &limit).worst,
        None,
        "never small above 30 MHz"
    );
}

#[test]
fn figures_that_cannot_be_are_refused() {
    let good = Waveform {
        hertz: 1e6,
        rise: 5e-9,
        duty: 0.4,
        amps: 1.0,
    };
    assert_eq!(good.problem(), None);
    let bad = [
        Waveform { hertz: 10.0, ..good },
        Waveform { duty: 1.0, ..good },
        Waveform { amps: -1.0, ..good },
        Waveform { rise: 0.5e-6, ..good },
        Waveform { rise: f64::NAN, ..good },
    ];
    assert!(bad.iter().all(|w| w.problem().is_some()));
}

/// Volts a metre broadside of a square loop of 1 A, `side` metres, `metres` away, added from short pieces.
fn pieces(side: f64, hertz: f64, metres: f64) -> f64 {
    let k = 2.0 * PI * hertz / LIGHT;
    let count = 200;
    let step = 4.0 * side / count as f64;
    let half = side / 2.0;
    let mut field = [Complex64::new(0.0, 0.0); 3];
    for n in 0..count {
        let along = (n as f64 + 0.5) * step;
        let (side_of, run) = ((along / side) as usize, along % side - half);
        let (at, way) = match side_of {
            0 => ([run, -half], [1.0, 0.0]),
            1 => ([half, run], [0.0, 1.0]),
            2 => ([-run, half], [-1.0, 0.0]),
            _ => ([-half, -run], [0.0, -1.0]),
        };
        let apart = [metres - at[0], -at[1], 0.0];
        let r = apart.iter().map(|v| v * v).sum::<f64>().sqrt();
        let out = apart.map(|v| v / r);
        let along = [way[0], way[1], 0.0];
        let cos = out.iter().zip(along).map(|(a, b)| a * b).sum::<f64>();
        let j = Complex64::i();
        let wave = (-j * k * r).exp() * 376.730_313 * step;
        let radial = wave / (2.0 * PI * r * r) * (1.0 + 1.0 / (j * k * r));
        let across = wave * j * k / (4.0 * PI * r) * (1.0 + 1.0 / (j * k * r) - 1.0 / (k * k * r * r));
        for axis in 0..3 {
            field[axis] += radial * cos * out[axis] + across * (cos * out[axis] - along[axis]);
        }
    }
    field.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}

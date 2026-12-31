//! The lumped network against closed forms and ngspice.

use std::f64::consts::PI;
use std::process::Command;

use super::*;

/// 100 nF and 10 µF, each with 10 mΩ and its own inductance, and a regulator of 1 mΩ and 20 nH.
fn two_capacitors() -> Vec<Series> {
    vec![
        Series {
            ohms: 0.01,
            henries: 1.5e-9,
            farads: Some(100e-9),
        },
        Series {
            ohms: 0.01,
            henries: 2.5e-9,
            farads: Some(10e-6),
        },
        Series {
            ohms: 0.001,
            henries: 20e-9,
            farads: None,
        },
    ]
}

#[test]
fn the_target_is_ripple_over_current() {
    assert_eq!(target(3.3, 0.05, 1.0), 0.165);
    assert_eq!(target(-5.0, 0.02, 0.5), 0.2);
}

#[test]
fn the_frequencies_run_from_ten_kilohertz_to_a_gigahertz() {
    let all = frequencies();
    assert_eq!(all.len(), 201);
    assert!((all[0] - 1e4).abs() < 1e-6 && (all[200] / 1e9 - 1.0).abs() < 1e-12);
}

/// Each capacitor alone dips to its resistance at 1/(2π√LC).
#[test]
fn a_capacitor_dips_to_its_resistance_where_it_resonates() {
    let one = Series {
        ohms: 0.02,
        henries: 1e-9,
        farads: Some(100e-9),
    };
    let f = 1.0 / (2.0 * PI * (1e-9f64 * 100e-9).sqrt());
    let curve = sweep(0.0, &[one], None, &[f, f * 0.9, f * 1.1]);
    assert!((curve.ohms[0] - 0.02).abs() < 1e-12);
    assert!(curve.ohms[1] > 0.02 && curve.ohms[2] > 0.02);
    assert!((curve.shares[0][0] - 1.0).abs() < 1e-12);
}

/// Between two capacitors the network peaks where their reactances cancel: ω² = (1/C₁ + 1/C₂) / (L₁ + L₂), and the
/// peak is X² / (R₁ + R₂) with X the reactance of either there. Both are for no resistance, so the peak moves by the
/// order of (R/X)² and its height by R/X.
#[test]
fn two_capacitors_peak_between_them_as_the_closed_form_says() {
    let [small, large, _] = two_capacitors()[..] else {
        unreachable!()
    };
    let (c1, c2) = (small.farads.unwrap(), large.farads.unwrap());
    let omega = ((1.0 / c1 + 1.0 / c2) / (small.henries + large.henries)).sqrt();
    let exact = omega / (2.0 * PI);
    let hertz: Vec<f64> = (0..20001).map(|n| exact * (0.9 + 0.2 * n as f64 / 20000.0)).collect();
    let curve = sweep(0.0, &[small, large], None, &hertz);
    let (at, peak) = curve
        .ohms
        .iter()
        .enumerate()
        .fold((0, 0.0), |b, (n, z)| if *z > b.1 { (n, *z) } else { b });
    let found = hertz[at];
    let reactance = omega * small.henries - 1.0 / (omega * c1);
    let height = reactance.powi(2) / (small.ohms + large.ohms);
    println!("peak at {found:.6e} Hz against {exact:.6e}, {peak:.4} Ω against {height:.4}");
    let lossy = (small.ohms + large.ohms) / reactance.abs();
    assert!((found / exact - 1.0).abs() < lossy.powi(2));
    assert!((peak / height - 1.0).abs() < lossy);
    // Round the peak current goes from one to the other, much more than reaches the load.
    assert!(curve.shares[0][at] > 5.0 && (curve.shares[0][at] / curve.shares[1][at] - 1.0).abs() < 0.01);
}

/// ngspice 46 on the same network, written as a netlist, from 10 kHz to 1 GHz.
#[test]
#[ignore = "needs ngspice"]
fn the_network_is_what_ngspice_finds() {
    let branches = two_capacitors();
    let mut net = String::from("decoupling\nI1 0 load 0 AC 1\nLS load n 0.3e-9\n");
    for (n, b) in branches.iter().enumerate() {
        net += &format!("R{n} n r{n} {:e}\nL{n} r{n} l{n} {:e}\n", b.ohms, b.henries);
        match b.farads {
            Some(c) => net += &format!("C{n} l{n} 0 {c:e}\n"),
            None => net += &format!("V{n} l{n} 0 0\n"),
        }
    }
    let folder = std::env::temp_dir().join(format!("ecad-decoupling-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let out = folder.join("out.txt");
    net += &format!(
        ".control\nset wr_singlescale\nset numdgt=15\nac dec 40 1e4 1e9\nwrdata {} mag(v(load))\n.endc\n.end\n",
        out.display()
    );
    let file = folder.join("network.cir");
    std::fs::write(&file, net).unwrap();
    let ran = Command::new("ngspice").arg("-b").arg(&file).output().expect("ngspice");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let text = std::fs::read_to_string(&out).unwrap();
    let rows: Vec<[f64; 2]> = text
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace().map(|w| w.parse::<f64>());
            Some([words.next()?.ok()?, words.next()?.ok()?])
        })
        .collect();
    assert_eq!(rows.len(), 201);
    let hertz: Vec<f64> = rows.iter().map(|r| r[0]).collect();
    let curve = sweep(0.3e-9, &branches, None, &hertz);
    let worst = rows
        .iter()
        .zip(&curve.ohms)
        .map(|(r, z)| (z / r[1] - 1.0).abs())
        .fold(0.0, f64::max);
    println!("most off ngspice: {worst:.2e}");
    assert!(worst < 1e-9, "{worst}");
    let _ = std::fs::remove_dir_all(folder);
}

/// What the paths share, put in front of the rest of each side by side, gives the figure for all at once.
#[test]
fn the_shared_inductance_gives_the_figure_for_all_at_once() {
    let alone = [1.2e-9, 1.6e-9, 3.0e-9];
    let common = answer::shared(1.0e-9, &alone);
    let gives = common + 1.0 / alone.iter().map(|h| 1.0 / (h - common)).sum::<f64>();
    assert!((gives / 1.0e-9 - 1.0).abs() < 1e-12 && common > 0.0 && common < 1.2e-9);
    assert_eq!(answer::shared(0.4e-9, &alone), 0.0);
}

#[test]
fn the_target_holds_up_to_where_the_pins_alone_reach_it() {
    let usual = crate::Ripple::default();
    // 198 mΩ against 0.67 nH: 0.198 / (2π · 0.67 nH).
    let reached = usual.up_to(Some(0.198), 0.67e-9);
    assert!((reached - 47.03e6).abs() < 0.01e6, "{reached}");
    assert_eq!(usual.up_to(None, 0.67e-9), HIGHEST);
    assert_eq!(usual.up_to(Some(0.198), 0.0), HIGHEST);
    let said = crate::Ripple {
        up_to: Some(20e6),
        ..usual
    };
    assert_eq!(said.up_to(Some(0.198), 0.67e-9), 20e6);
}

#[test]
fn copper_that_joins_nothing_is_said_in_words_for_decoupling() {
    let problem = crate::Problem::new(crate::loops::NOT_JOINED);
    let crate::Failure::Problems(said) = super::answer::in_own_words(crate::Failure::Problems(vec![problem])) else {
        panic!("still problems");
    };
    assert!(
        said[0].text.starts_with("No capacitor is joined to this load"),
        "{}",
        said[0].text
    );
}

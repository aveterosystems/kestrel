use std::fmt::Write;

use super::lines::number;
use super::*;

/// The same as the crate's, from text.
fn read(text: impl AsRef<[u8]>) -> Result<(Ibis, Vec<Note>), Vec<Note>> {
    super::read(text.as_ref())
}

const SUPPLY: f64 = 3.3;
/// The pullup and the pulldown of the made up buffer, as resistors when fully on.
const PULLUP: f64 = 30.0;
const PULLDOWN: f64 = 20.0;
/// It switches in a straight line over this long.
const SWITCH: f64 = 1e-9;

/// The voltage at the die of the made up buffer into a resistor to a voltage, with C_comp, worked out by Runge and
/// Kutta in steps far finer than the reader's, apart from the code under test.
fn exact_waveform(r_fixture: f64, v_fixture: f64, c_comp: f64, is_rising: bool) -> Vec<(f64, f64)> {
    let shares = |t: f64| {
        let on = (t / SWITCH).clamp(0.0, 1.0);
        if is_rising { (on, 1.0 - on) } else { (1.0 - on, on) }
    };
    let out_of_die = |t: f64, v: f64| {
        let (ku, kd) = shares(t);
        ku * (SUPPLY - v) / PULLUP - kd * v / PULLDOWN - (v - v_fixture) / r_fixture
    };
    let (ku, kd) = shares(0.0);
    let mut v = (ku * SUPPLY / PULLUP + v_fixture / r_fixture) / (ku / PULLUP + kd / PULLDOWN + 1.0 / r_fixture);
    let (step, fine) = (2e-11, 2000);
    let h = step / fine as f64;
    let mut out = vec![(0.0, v)];
    for n in 0..150 {
        for m in 0..fine {
            let t = n as f64 * step + m as f64 * h;
            if c_comp == 0.0 {
                break;
            }
            let k1 = out_of_die(t, v) / c_comp;
            let k2 = out_of_die(t + h / 2.0, v + h / 2.0 * k1) / c_comp;
            let k3 = out_of_die(t + h / 2.0, v + h / 2.0 * k2) / c_comp;
            let k4 = out_of_die(t + h, v + h * k3) / c_comp;
            v += h / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        }
        let t = (n + 1) as f64 * step;
        if c_comp == 0.0 {
            let (ku, kd) = shares(t);
            v = (ku * SUPPLY / PULLUP + v_fixture / r_fixture) / (ku / PULLUP + kd / PULLDOWN + 1.0 / r_fixture);
        }
        out.push((t, v));
    }
    out
}

/// A file for the made up buffer, with its waveforms into 50 Ω to ground and to the supply.
fn made_up(c_comp: f64) -> String {
    let mut text = String::from(
        "[IBIS Ver] 3.2\n[Comment Char] #_char\n[File Name] made_up.ibs\n[File Rev] 1.0\n# a comment | with a bar\n\
         [Component] Made\n[Manufacturer] Nobody\n[Package]\nR_pkg 0.1 NA NA\nL_pkg 2nH 1n 3n\nC_pkg 0.5pF NA NA\n\
         [Pin] signal_name model_name R_pin L_pin C_pin\n1 OUT driver 0.2 NA NA\n2 IN receiver NA NA NA\n3 GND GND\n",
    );
    let _ = write!(
        text,
        "[Model] driver\nModel_type I/O\nVinl = 0.8V\nVinh = 2.0\nC_comp {c_comp} NA NA\n[Voltage Range] 3.3 3.0 3.6\n"
    );
    text += "[Pulldown]\n";
    for v in [-3.3, 0.0, 3.3, 6.6] {
        let _ = writeln!(text, "{v} {:e} NA NA", v / PULLDOWN);
    }
    text += "[Pullup]\n";
    for v in [-3.3, 0.0, 3.3, 6.6] {
        let _ = writeln!(text, "{v} {:e} NA NA", -v / PULLUP);
    }
    text += "[GND Clamp]\n-3.3 -1 NA NA\n-0.6 0 NA NA\n3.3 0 NA NA\n";
    text += "[Ramp]\ndV/dt_r 1.0/0.6n NA NA\ndV/dt_f 1.0/0.6n NA NA\nR_load = 50\n";
    for (keyword, is_rising) in [("Rising", true), ("Falling", false)] {
        for v_fixture in [0.0, SUPPLY] {
            let _ = writeln!(text, "[{keyword} Waveform]\nR_fixture = 50\nV_fixture = {v_fixture}");
            for (t, v) in exact_waveform(50.0, v_fixture, c_comp, is_rising) {
                let _ = writeln!(text, "{t:e} {v:.9} NA NA");
            }
        }
    }
    text += "[Model] receiver\nModel_type Input\nVinl = 0.8\nVinh = 2.0\nC_comp 2p NA NA\n[Voltage Range] 3.3 NA NA\n";
    text += "[GND Clamp]\n-3.3 -1 NA NA\n-0.6 0 NA NA\n3.3 0 NA NA\n[End]\n";
    text
}

#[test]
fn numbers_are_read_as_ibis_writes_them() {
    let cases = [
        ("2.5", 2.5),
        ("3.3V", 3.3),
        ("2.1nH", 2.1e-9),
        ("15p", 15e-12),
        ("-1e-3", -1e-3),
        ("4M", 4e6),
    ];
    for (word, value) in cases {
        let read = number(word).unwrap();
        assert!((read - value).abs() <= 1e-12 * value.abs(), "{word}: {read}");
    }
    assert!(number("NA").unwrap().is_nan());
    assert_eq!(number("ohm"), None);
    assert_eq!(number("5e"), Some(5.0));
}

#[test]
fn a_file_is_read_with_its_package_pins_and_tables() {
    let (ibis, notes) = read(made_up(1e-12)).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(ibis.version, "3.2");
    let component = &ibis.components[0];
    assert_eq!(component.manufacturer, "Nobody");
    let pin = component.pin("1").unwrap();
    let [r, l, c] = component.package_of(pin, Corner::Maximum);
    assert!(
        (r - 0.2).abs() + (l - 3e-9).abs() + (c - 0.5e-12).abs() < 1e-15,
        "{r} {l} {c}"
    );
    let model = ibis.model("DRIVER").unwrap();
    assert_eq!(model.kind, Kind::InputOutput);
    assert_eq!((model.vinl[0], model.vinh[0]), (0.8, 2.0));
    assert_eq!(Corner::Minimum.of(model.voltage), 3.0);
    assert_eq!((model.pulldown.len(), model.rising.len()), (4, 2));
    assert_eq!(model.rising[1].v_fixture[0], SUPPLY);
    assert_eq!(ibis.models_of(pin)[0].name, "driver");
}

#[test]
fn a_damaged_file_is_reported_and_never_panics() {
    let good = made_up(1e-12);
    let lines: Vec<&str> = good.lines().collect();
    // Cut short anywhere, it must say so.
    for end in 0..lines.len() - 1 {
        let notes = read(lines[..end].join("\n")).unwrap_err();
        assert!(notes.iter().any(|note| note.is_error), "cut after {end} lines");
    }
    let broken = [
        ("1 OUT driver", "1 OUT nothing"),
        ("-0.6 0 NA NA", "-0.6 zero NA NA"),
        ("Model_type Input", "Model_type Sideways"),
        ("[Voltage Range] 3.3 NA NA", ""),
        ("[Manufacturer] Nobody", ""),
        ("[IBIS Ver] 3.2", ""),
    ];
    for (from, to) in broken {
        let notes = read(good.replacen(from, to, 1)).unwrap_err();
        assert!(notes.iter().any(|note| note.is_error), "{from}");
    }
    let backwards = good.replacen("2e-11 ", "9e-9 ", 1);
    assert!(read(&backwards).is_err());
    for text in [
        "",
        "[",
        "[]\n[End]",
        "\u{0}\u{1}[IBIS Ver",
        "[Component]\n[Pin]\n1\n[End]",
    ] {
        assert!(read(text).is_err(), "{text:?}");
    }
}

#[test]
fn switching_follows_from_two_waveforms() {
    let (ibis, _) = read(made_up(0.0)).unwrap();
    let model = ibis.model("driver").unwrap();
    let buffer = Buffer::new(model, Corner::Typical);
    for is_rising in [true, false] {
        let switching = Switching::new(model, &buffer, Corner::Typical, is_rising).unwrap();
        for t in [0.0, 0.25e-9, 0.5e-9, 0.9e-9, 2e-9] {
            let (ku, kd) = switching.at(t);
            let on = (t / SWITCH).min(1.0);
            let wanted = if is_rising { (on, 1.0 - on) } else { (1.0 - on, on) };
            // The rows are 20 ps apart, and the voltage is read in a straight line between them.
            assert!(
                (ku - wanted.0).abs() < 1e-4 && (kd - wanted.1).abs() < 1e-4,
                "{t}: {ku} {kd}"
            );
        }
    }
}

#[test]
fn a_driver_gives_back_its_own_waveforms_into_their_loads() {
    let (ibis, _) = read(made_up(3e-12)).unwrap();
    let model = ibis.model("driver").unwrap();
    for (is_rising, which) in [(true, 0), (true, 1), (false, 0), (false, 1)] {
        let waveform = &(if is_rising { &model.rising } else { &model.falling })[which];
        let ours = into_fixture(model, Corner::Typical, is_rising, which).unwrap();
        let worst = ours
            .iter()
            .map(|&(t, v)| (v - buffer::volts_at(waveform, Corner::Typical, t).0).abs())
            .fold(0.0, f64::max);
        assert!(worst < 2e-4 * SUPPLY, "{is_rising} {which}: {worst}");
    }
}

/// As TI's TXU0104 does: two loads that tell almost nothing apart, written to a few figures.
#[test]
fn a_model_whose_waveforms_contradict_each_other_is_found() {
    let (ibis, _) = read(made_up(3e-12)).unwrap();
    let mut model = ibis.model("driver").unwrap().clone();
    let off = |model: &Model| off_own_waveforms(model, Corner::Typical, true).unwrap();
    assert!(off(&model) < 1e-3, "{}", off(&model));
    model.rising[1] = model.rising[0].clone();
    model.rising[1].v_fixture = [0.01; 3];
    for (_, volts) in &mut model.rising[1].rows {
        *volts = volts.map(|v| (v * 10.0).round() / 10.0);
    }
    assert!(off(&model) > OWN_WITHIN, "{}", off(&model));
    assert!(off_own_waveforms(ibis.model("receiver").unwrap(), Corner::Typical, true).is_none());
}

#[test]
fn a_ramp_alone_switches_in_a_straight_line() {
    let text = made_up(1e-12);
    let start = text.find("[Rising Waveform]").unwrap();
    let end = text.find("[Model] receiver").unwrap();
    let (ibis, _) = read(format!("{}{}", &text[..start], &text[end..])).unwrap();
    let model = ibis.model("driver").unwrap();
    let buffer = Buffer::new(model, Corner::Typical);
    let switching = Switching::new(model, &buffer, Corner::Typical, true).unwrap();
    assert!((switching.end() - 1e-9).abs() < 1e-18);
    assert_eq!(switching.at(0.5e-9), (0.5, 0.5));
}

#[test]
fn a_receiver_does_not_switch() {
    let (ibis, _) = read(made_up(1e-12)).unwrap();
    let model = ibis.model("receiver").unwrap();
    assert!(Switching::new(model, &Buffer::new(model, Corner::Typical), Corner::Typical, true).is_none());
}

/// KiCad's own test files, from scripts/corpus.sh. Its file for 3.2 names a model Output that it never defines.
#[test]
#[ignore]
fn kicad_test_files_are_read() {
    let corpus = std::env::var("ECAD_CORPUS")
        .unwrap_or_else(|_| format!("{}/.cache/ecad-corpus", std::env::var("HOME").unwrap()));
    let text = |name: &str| std::fs::read(format!("{corpus}/kicad/qa/tools/ibis/{name}")).unwrap();
    for name in ["ibis_v1_1.ibs", "ibis_v2_1.ibs"] {
        let (ibis, notes) = read(text(name)).unwrap_or_else(|notes| panic!("{name}: {notes:#?}"));
        assert!(!ibis.models.is_empty(), "{name}: {notes:?}");
    }
    let notes = read(text("ibis_v3_2.ibs")).unwrap_err();
    assert!(
        notes.iter().all(|note| note.text.contains("names model Output")),
        "{notes:#?}"
    );
    assert_eq!(notes.len(), 4);
}

#[test]
fn the_solver_finds_a_root_far_away_and_where_the_slope_is_flat() {
    let root = die::solve(|x| (1.0 - x, -1.0), 0.0);
    assert!((root - 1.0).abs() < 1e-9, "{root}");
    // A clamp that is off has no slope, so Newton's method alone would not move.
    let flat = |x: f64| if x < 3.0 { (1.0, 0.0) } else { (3.5 - x, -1.0) };
    let root = die::solve(flat, 0.0);
    assert!((root - 3.5).abs() < 1e-9, "{root}");
}

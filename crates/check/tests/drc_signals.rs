//! Return paths and crosstalk on boards whose answer is known on paper. KiCad has no such checks to compare with.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_check::drc::{Checked, Finding, Kind, Limit, Progress};
use ecad_model::{Board, DesignSettings, LayerId, NetClass, NetId, SignalChecks};
use ecad_rules::Rules;
use ecad_sim::impedance::{Section, Stackup, Strip, solve, step_noise};

/// Four layers: a plane of GND under the top, a plane of PWR over the bottom. In1 says it is for power, In2 does not
/// and is a plane by how much of it is filled.
const START: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (4 "In1.Cu" power) (6 "In2.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user)
        (3 "B.Mask" user) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
    (setup (stackup
        (layer "F.Mask" (type "Top Solder Mask") (thickness 0.01))
        (layer "F.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 1" (type "prepreg") (thickness 0.2) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
        (layer "In1.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 2" (type "core") (thickness 1.0) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
        (layer "In2.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 3" (type "prepreg") (thickness 0.2) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
        (layer "B.Cu" (type "copper") (thickness 0.035))
        (layer "B.Mask" (type "Bottom Solder Mask") (thickness 0.01))))
    (net 0 "") (net 1 "SIG") (net 2 "GND") (net 3 "PWR") (net 4 "LOUD")
    (gr_rect (start 0 0) (end 100 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
"#;

const PROJECT: &str = r#"{"board": {"design_settings": {"rules": {}, "rule_severities": {"track_dangling": "ignore",
    "via_dangling": "ignore", "unconnected_items": "ignore", "isolated_copper": "ignore"}, "drc_exclusions": []}},
    "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.2}]}}"#;

const NAMES: [&str; 5] = ["", "SIG", "GND", "PWR", "LOUD"];

/// A board with its project, as files that go away again.
struct Files(PathBuf);

impl Files {
    fn new(name: &str, start: &str, body: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-signals-{}-{count}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("board.kicad_pcb"), format!("{start}{body})")).unwrap();
        std::fs::write(folder.join("board.kicad_pro"), PROJECT).unwrap();
        Self(folder)
    }

    /// The board, with SIG in a class of its own that is checked as `checks` says.
    fn load(&self, checks: SignalChecks) -> (Board, DesignSettings) {
        let path = self.0.join("board.kicad_pcb");
        let loaded = ecad_kicad::load_board(&path).unwrap();
        let settings = ecad_kicad::load_settings(&path, &loaded).unwrap();
        let mut board = loaded.board;
        let classes = Arc::make_mut(&mut board.classes);
        classes.push(NetClass {
            name: "Fast".into(),
            ..classes.first().cloned().unwrap_or_default()
        });
        let fast = classes.len() as u32 - 1;
        Arc::make_mut(&mut board.nets)[1].class = fast;
        board.signal_checks = Arc::new(SignalChecks {
            classes: vec!["Fast".into()],
            ..checks
        });
        (board, settings)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn no_text(_: &Board, _: &ecad_model::Text, _: Option<&ecad_model::Footprint>) -> ecad_rules::shape::Strokes {
    Default::default()
}

fn checked(board: &Board, settings: &DesignSettings) -> Checked {
    Checked::new(Rules::new(board, settings, no_text), &Progress::default()).unwrap()
}

fn of_kind(checked: &Checked, kind: Kind) -> Vec<Finding> {
    checked.findings().into_iter().filter(|f| f.kind == kind).collect()
}

fn track(net: u32, layer: &str, from: (f64, f64), to: (f64, f64), width: f64) -> String {
    let ((a, b), (c, d)) = (from, to);
    format!(
        "(segment (start {a} {b}) (end {c} {d}) (width {width}) (layer \"{layer}\") (net {net}) (uuid \"t-{net}-{a}-{b}-{layer}\"))\n"
    )
}

fn via(net: u32, (x, y): (f64, f64)) -> String {
    format!("(via (at {x} {y}) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net {net}))\n")
}

/// A copper area over the whole board, filled with the given pieces.
fn zone(net: u32, layer: &str, pieces: &[[(f64, f64); 2]]) -> String {
    let rect = |[(a, b), (c, d)]: [(f64, f64); 2]| format!("(pts (xy {a} {b}) (xy {c} {b}) (xy {c} {d}) (xy {a} {d}))");
    let fills: String = pieces
        .iter()
        .map(|&p| format!("(filled_polygon (layer \"{layer}\") {})", rect(p)))
        .collect();
    format!(
        "(zone (net {net}) (net_name \"{}\") (layer \"{layer}\") (hatch edge 0.5) (connect_pads (clearance 0.2))
        (min_thickness 0.1) (fill yes) (polygon {}) {fills})\n",
        NAMES[net as usize],
        rect([(0.0, 0.0), (100.0, 60.0)])
    )
}

fn capacitor(at: (f64, f64), nets: [u32; 2]) -> String {
    let pad = |n: usize, x: f64| {
        let net = nets[n];
        format!(
            "(pad \"{}\" smd rect (at {x} 0) (size 0.5 0.5) (layers \"F.Cu\") (net {net} \"{}\"))",
            n + 1,
            NAMES[net as usize]
        )
    };
    format!(
        "(footprint \"C_0402\" (layer \"F.Cu\") (at {} {}) (property \"Reference\" \"C1\" (at 0 0) (layer \"F.SilkS\")) {} {})\n",
        at.0,
        at.1,
        pad(0, -0.5),
        pad(1, 0.5)
    )
}

const MM: f64 = 1e6;

/// GND on In1 with a gap of 1 mm across the board from x = 40 to 41, and up to y = 50 only. PWR fills In2.
fn planes() -> String {
    zone(2, "In1.Cu", &[[(0.0, 0.0), (40.0, 50.0)], [(41.0, 0.0), (100.0, 50.0)]])
        + &zone(3, "In2.Cu", &[[(0.0, 0.0), (100.0, 60.0)]])
}

#[test]
fn a_track_over_a_gap_or_beyond_the_edge_of_its_plane_is_found_with_how_far_it_runs_bare() {
    let body = planes()
        + &track(1, "F.Cu", (10.0, 10.0), (60.0, 10.0), 0.2)
        + &track(1, "F.Cu", (50.0, 20.0), (90.0, 20.0), 0.2)
        + &track(1, "F.Cu", (90.0, 40.0), (90.0, 58.0), 0.2)
        + &track(1, "B.Cu", (10.0, 30.0), (60.0, 30.0), 0.2)
        + &track(4, "F.Cu", (10.0, 5.0), (60.0, 5.0), 0.2);
    let files = Files::new("gaps", START, &body);
    let gaps = SignalChecks {
        gaps: true,
        ..Default::default()
    };
    let (board, settings) = files.load(gaps);
    let found = of_kind(&checked(&board, &settings), Kind::ReferenceGap);
    let mut lengths: Vec<(f64, f64)> = found
        .iter()
        .map(|f| (f.found.unwrap() as f64 / MM, f.at.y as f64 / MM))
        .collect();
    lengths.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(lengths.len(), 2, "{found:#?}");
    // The plane's corners are exact, and the ends are found to within a micrometre.
    assert!(
        (lengths[0].0 - 1.0).abs() < 0.002 && lengths[0].1 == 10.0,
        "{lengths:?}"
    );
    assert!((lengths[1].0 - 8.0).abs() < 0.002, "{lengths:?}");
    let notes: Vec<&str> = found.iter().map(|f| f.note.as_deref().unwrap()).collect();
    assert!(
        notes.iter().any(|n| n.contains("crosses a gap in GND on In1.Cu")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.contains("past the edge of GND on In1.Cu")),
        "{notes:?}"
    );
}

#[test]
fn the_checks_are_off_until_switched_on_and_only_for_the_chosen_classes() {
    let body = planes()
        + &track(1, "F.Cu", (10.0, 10.0), (60.0, 10.0), 0.2)
        + &track(4, "F.Cu", (10.0, 12.0), (60.0, 12.0), 0.2);
    let files = Files::new("off", START, &body);
    let (board, settings) = files.load(SignalChecks::default());
    assert_eq!(of_kind(&checked(&board, &settings), Kind::ReferenceGap), []);
    let mut board = board;
    board.signal_checks = Arc::new(SignalChecks {
        gaps: true,
        classes: vec!["Slow".into()],
        ..Default::default()
    });
    assert_eq!(of_kind(&checked(&board, &settings), Kind::ReferenceGap), []);
}

/// A signal from the top, over GND, through a via to the bottom, over PWR.
fn layer_change(more: &str, in2: u32) -> (Files, Board, DesignSettings) {
    let in1 = zone(2, "In1.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]);
    let body = in1
        + &zone(in2, "In2.Cu", &[[(0.0, 0.0), (100.0, 60.0)]])
        + &track(1, "F.Cu", (10.0, 30.0), (20.0, 30.0), 0.2)
        + &via(1, (20.0, 30.0))
        + &track(1, "B.Cu", (20.0, 30.0), (40.0, 30.0), 0.2)
        + more;
    let files = Files::new("change", START, &body);
    let (board, settings) = files.load(SignalChecks {
        changes: true,
        ..Default::default()
    });
    (files, board, settings)
}

#[test]
fn a_change_between_planes_of_two_nets_needs_a_capacitor_between_them_close_by() {
    let (_files, board, settings) = layer_change("", 3);
    let found = of_kind(&checked(&board, &settings), Kind::ReferenceChange);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].wanted, Some(Limit::AtMost(5_080_000)));
    assert_eq!(found[0].found, None, "nothing within four times the distance");
    let note = found[0].note.as_deref().unwrap();
    assert!(
        note.contains("from GND on In1.Cu to PWR on In2.Cu") && note.contains("capacitor between GND and PWR"),
        "{note}"
    );
    let (_files, board, settings) = layer_change(&capacitor((23.0, 30.0), [2, 3]), 3);
    assert_eq!(of_kind(&checked(&board, &settings), Kind::ReferenceChange), []);
    // 12 mm away is too far, and the finding says how far.
    let (_files, board, settings) = layer_change(&capacitor((32.5, 30.0), [2, 3]), 3);
    let found = of_kind(&checked(&board, &settings), Kind::ReferenceChange);
    assert_eq!(found.iter().map(|f| f.found).collect::<Vec<_>>(), [Some(12_000_000)]);
}

#[test]
fn a_change_between_planes_of_one_net_needs_a_via_of_that_net_close_by() {
    let (_files, board, settings) = layer_change("", 2);
    let found = of_kind(&checked(&board, &settings), Kind::ReferenceChange);
    assert_eq!(found.len(), 1);
    assert!(found[0].note.as_deref().unwrap().contains("Add a GND via"));
    let (_files, board, settings) = layer_change(&via(2, (24.0, 30.0)), 2);
    assert_eq!(of_kind(&checked(&board, &settings), Kind::ReferenceChange), []);
    let (_files, board, settings) = layer_change(&via(2, (30.0, 30.0)), 2);
    let found = of_kind(&checked(&board, &settings), Kind::ReferenceChange);
    assert_eq!(found.iter().map(|f| f.found).collect::<Vec<_>>(), [Some(10_000_000)]);
    // A capacitor does not join two planes of one net.
    let (_files, board, settings) = layer_change(&capacitor((22.0, 30.0), [2, 3]), 2);
    assert_eq!(of_kind(&checked(&board, &settings), Kind::ReferenceChange).len(), 1);
}

/// A stripline: planes on F.Cu and In2.Cu, 0.5 mm of insulation of 4.0 on each side of In1.Cu, whose copper is so
/// thin that the closed forms for copper without thickness hold.
const STRIPLINE: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" power) (4 "In1.Cu" signal) (6 "In2.Cu" power) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
    (setup (stackup
        (layer "F.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 1" (type "core") (thickness 0.5) (material "FR4") (epsilon_r 4.0) (loss_tangent 0))
        (layer "In1.Cu" (type "copper") (thickness 0.0002))
        (layer "dielectric 2" (type "prepreg") (thickness 0.5) (material "FR4") (epsilon_r 4.0) (loss_tangent 0))
        (layer "In2.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 3" (type "core") (thickness 0.5) (material "FR4") (epsilon_r 4.0) (loss_tangent 0))
        (layer "B.Cu" (type "copper") (thickness 0.035))))
    (net 0 "") (net 1 "SIG") (net 2 "GND") (net 3 "PWR") (net 4 "LOUD")
    (gr_rect (start 0 0) (end 100 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
"#;

/// Complete elliptic integral of the first kind, by the arithmetic-geometric mean.
fn elliptic(k: f64) -> f64 {
    let (mut a, mut b) = (1.0, (1.0 - k * k).sqrt());
    while (a - b).abs() > 1e-15 {
        (a, b) = ((a + b) / 2.0, (a * b).sqrt());
    }
    std::f64::consts::PI / (2.0 * a)
}

/// Near-end crosstalk of edge-coupled striplines without thickness, from their even and odd impedances (Cohn, IRE
/// Trans. MTT 3, 1955): in a uniform insulation it is (Ze − Zo) / 2(Ze + Zo).
fn cohn(width: f64, gap: f64, spacing: f64) -> f64 {
    let quarter = std::f64::consts::PI / (2.0 * spacing);
    let impedance = |k: f64| elliptic((1.0 - k * k).sqrt()) / elliptic(k);
    let even = impedance((quarter * width).tanh() * (quarter * (width + gap)).tanh());
    let odd = impedance((quarter * width).tanh() / (quarter * (width + gap)).tanh());
    (even - odd) / (2.0 * (even + odd))
}

/// The crosstalk found between two tracks `apart` mm apart from middle to middle, `length` mm long, in `files`' stack.
fn found_between(name: &str, stack: &str, planes: &str, layer: &str, width: f64, apart: f64, length: f64) -> f64 {
    let body = planes.to_string()
        + &track(1, layer, (10.0, 30.0), (10.0 + length, 30.0), width)
        + &track(4, layer, (10.0, 30.0 + apart), (10.0 + length, 30.0 + apart), width);
    let files = Files::new(name, stack, &body);
    let (board, settings) = files.load(SignalChecks {
        crosstalk: true,
        crosstalk_limit: 0.0,
        ..Default::default()
    });
    let found = of_kind(&checked(&board, &settings), Kind::Crosstalk);
    assert_eq!(found.len(), 1, "{found:#?}");
    found[0].found.unwrap() as f64 / 1e6
}

#[test]
fn crosstalk_of_a_stripline_pair_is_that_of_cohn_and_grows_with_length_until_it_saturates() {
    let planes = zone(2, "F.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]) + &zone(2, "In2.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]);
    let pair = |length: f64| found_between("stripline", STRIPLINE, &planes, "In1.Cu", 0.3, 1.0, length);
    // The planes' faces are 1.0002 mm apart, less their own copper. 0.7 mm apart the coupling is weak.
    let truth = cohn(0.3, 0.7, 1.0002);
    let saturated = pair(50.0);
    assert!((saturated / truth - 1.0).abs() < 0.002, "{saturated} against {truth}");
    // 2 mm at √4 / c is 26.7 ps there, which is over half of 50 ps, so near-end crosstalk is not yet whole.
    let short = pair(2.0);
    let expected = truth * 2.0 * 2e-3 * 2.0 / 299_792_458.0 / 50e-12;
    assert!((short / expected - 1.0).abs() < 0.003, "{short} against {expected}");
}

/// 0.2 mm apart the coupling is strong, and the finding is the exact answer for the two lines.
#[test]
fn crosstalk_of_strongly_coupled_lines_is_the_exact_answer() {
    let planes = zone(2, "F.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]) + &zone(2, "In2.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]);
    let found = found_between("strong", STRIPLINE, &planes, "In1.Cu", 0.3, 0.5, 50.0);
    let files = Files::new("strong", STRIPLINE, &planes);
    let (board, _) = files.load(SignalChecks::default());
    let layer = |name: &str| board.layer(name).unwrap();
    let section = Section {
        tracks: vec![
            Strip {
                layer: layer("In1.Cu"),
                left: -150_000,
                right: 150_000,
            },
            Strip {
                layer: layer("In1.Cu"),
                left: -650_000,
                right: -350_000,
            },
        ],
        returns: vec![Strip::plane(layer("F.Cu")), Strip::plane(layer("In2.Cu"))],
        floating: vec![],
        masked: true,
    };
    let answer = solve(&Stackup::new(&board).unwrap(), &section).unwrap();
    let exact = step_noise(&answer.capacitance, &answer.inductance, 1, 0.05, 50e-12).unwrap();
    let weak = answer.crosstalk(0, 1).unwrap().near;
    assert!((found - exact.near[0].abs()).abs() < 1e-6, "{found} against {exact:?}");
    // Here the coefficient for weak coupling would be 1.6 % low.
    assert!(weak < 0.99 * found && weak > 0.97 * found, "{weak} against {found}");
}

#[test]
fn crosstalk_is_the_figure_of_the_simulation_and_is_found_only_over_the_limit() {
    let body = planes()
        + &track(1, "F.Cu", (10.0, 10.0), (35.0, 10.0), 0.2)
        + &track(4, "F.Cu", (10.0, 11.0), (35.0, 11.0), 0.2);
    let files = Files::new("microstrip", START, &body);
    let (board, settings) = files.load(SignalChecks {
        crosstalk: true,
        crosstalk_limit: 0.0,
        ..Default::default()
    });
    let found = of_kind(&checked(&board, &settings), Kind::Crosstalk);
    assert_eq!(found.len(), 1);
    let stack = Stackup::new(&board).unwrap();
    let strip = |left, right| Strip {
        layer: LayerId(0),
        left,
        right,
    };
    let section = Section {
        tracks: vec![strip(0, 200_000), strip(1_000_000, 1_200_000)],
        returns: vec![Strip::plane(board.layer("In1.Cu").unwrap())],
        floating: vec![],
        masked: true,
    };
    let answer = solve(&stack, &section).unwrap();
    let coupling = answer.crosstalk(0, 1).unwrap();
    assert!(coupling.near < 0.03, "weakly coupled: {coupling:?}");
    let rise = 50e-12;
    let near = coupling.near * (2.0 * 25e-3 * answer.tracks[0].delay / rise).min(1.0);
    let far = (coupling.far * 25e-3 / rise).abs();
    let share = found[0].found.unwrap() as f64 / 1e6;
    assert!((share - near.max(far)).abs() < 1e-6, "{share} against {near} and {far}");
    assert_eq!(found[0].items.len(), 2);
    // Just over what was found, nothing is.
    let mut board = board;
    let over = SignalChecks {
        crosstalk_limit: share + 1e-4,
        ..(*board.signal_checks).clone()
    };
    board.signal_checks = Arc::new(over);
    assert_eq!(of_kind(&checked(&board, &settings), Kind::Crosstalk), []);
}

/// Two signal layers between planes on F.Cu and B.Cu, 0.2 mm apart, with 0.3 mm to each plane.
const BROADSIDE: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" power) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" power) (25 "Edge.Cuts" user))
    (setup (stackup
        (layer "F.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 1" (type "core") (thickness 0.3) (material "FR4") (epsilon_r 4.2) (loss_tangent 0))
        (layer "In1.Cu" (type "copper") (thickness 0.018))
        (layer "dielectric 2" (type "prepreg") (thickness 0.2) (material "FR4") (epsilon_r 4.0) (loss_tangent 0))
        (layer "In2.Cu" (type "copper") (thickness 0.018))
        (layer "dielectric 3" (type "core") (thickness 0.3) (material "FR4") (epsilon_r 4.2) (loss_tangent 0))
        (layer "B.Cu" (type "copper") (thickness 0.035))))
    (net 0 "") (net 1 "SIG") (net 2 "GND") (net 3 "PWR") (net 4 "LOUD")
    (gr_rect (start 0 0) (end 100 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
"#;

/// A track on the layer over it, with no plane between, is found and its figure is that of the two in one cut.
#[test]
fn a_track_on_another_layer_with_no_plane_between_is_found() {
    let planes = zone(2, "F.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]) + &zone(2, "B.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]);
    let body = planes.clone()
        + &track(1, "In1.Cu", (10.0, 30.0), (40.0, 30.0), 0.15)
        + &track(4, "In2.Cu", (10.0, 30.8), (40.0, 30.8), 0.15);
    let files = Files::new("broadside", BROADSIDE, &body);
    let (board, settings) = files.load(SignalChecks {
        crosstalk: true,
        crosstalk_limit: 0.0,
        ..Default::default()
    });
    let found = of_kind(&checked(&board, &settings), Kind::Crosstalk);
    assert_eq!(found.len(), 1, "{found:#?}");
    let note = found[0].note.as_deref().unwrap();
    assert!(note.starts_with("LOUD runs over SIG on In2.Cu."), "{note}");
    let layer = |name: &str| board.layer(name).unwrap();
    let section = Section {
        tracks: vec![
            Strip {
                layer: layer("In1.Cu"),
                left: -75_000,
                right: 75_000,
            },
            Strip {
                layer: layer("In2.Cu"),
                left: -875_000,
                right: -725_000,
            },
        ],
        returns: vec![Strip::plane(layer("F.Cu")), Strip::plane(layer("B.Cu"))],
        floating: vec![],
        masked: true,
    };
    let answer = solve(&Stackup::new(&board).unwrap(), &section).unwrap();
    let coupling = answer.crosstalk(0, 1).unwrap();
    let rise = 50e-12;
    let near = coupling.near * (2.0 * 30e-3 * answer.tracks[0].delay / rise).min(1.0);
    let far = (coupling.far * 30e-3 / rise).abs();
    let share = found[0].found.unwrap() as f64 / 1e6;
    assert!((share - near.max(far)).abs() < 1e-6, "{share} against {near} and {far}");
    // Beyond a plane it is not looked at.
    let body = planes
        + &zone(2, "In2.Cu", &[[(0.0, 0.0), (100.0, 60.0)]])
        + &track(1, "In1.Cu", (10.0, 30.0), (40.0, 30.0), 0.15)
        + &track(4, "B.Cu", (10.0, 30.0), (40.0, 30.0), 0.15);
    let files = Files::new("beyond", BROADSIDE, &body);
    let (board, settings) = files.load(SignalChecks {
        crosstalk: true,
        crosstalk_limit: 0.0,
        ..Default::default()
    });
    assert_eq!(of_kind(&checked(&board, &settings), Kind::Crosstalk), []);
}

/// With a track under the loud one on the layer below, beside the quiet one: grounded it shields, floating it passes
/// on more than a third signal would, as the solver's matrices in `ecad-sim`'s tests show against NGSolve.
#[test]
fn a_track_under_the_loud_one_shields_as_far_as_it_is_grounded() {
    let planes = zone(2, "F.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]) + &zone(2, "B.Cu", &[[(0.0, 0.0), (100.0, 60.0)]]);
    let with = |net: u32| {
        let body = planes.clone()
            + &track(1, "In1.Cu", (10.0, 30.0), (40.0, 30.0), 0.15)
            + &track(net, "In1.Cu", (10.0, 30.3), (40.0, 30.3), 0.15)
            + &track(4, "In2.Cu", (10.0, 30.3), (40.0, 30.3), 0.15);
        let files = Files::new("between", BROADSIDE, &body);
        let (board, settings) = files.load(SignalChecks {
            crosstalk: true,
            crosstalk_limit: 0.0,
            ..Default::default()
        });
        let found = of_kind(&checked(&board, &settings), Kind::Crosstalk);
        let from_loud = found
            .iter()
            .find(|f| f.note.as_deref().is_some_and(|n| n.starts_with("LOUD")));
        from_loud.map_or(0.0, |f| f.found.unwrap() as f64 / 1e6)
    };
    let (grounded, floating, signal) = (with(2), with(0), with(3));
    // 6.3, 8.3 and 10.4 % when this was written.
    assert!(grounded < 0.85 * signal, "{grounded} against {signal}");
    assert!(floating > 1.1 * signal, "{floating} against {signal}");
}

#[test]
fn beyond_the_cutoff_crosstalk_is_too_small_to_matter() {
    let files = Files::new("cutoff", START, &planes());
    let (board, _) = files.load(SignalChecks::default());
    let stack = Stackup::new(&board).unwrap();
    let strip = |left, right| Strip {
        layer: LayerId(0),
        left,
        right,
    };
    // 80 times the 0.235 mm from the middle of the top copper to that of the plane under it.
    let gap = 18_800_000;
    for width in [100_000, 200_000, 400_000] {
        let section = Section {
            tracks: vec![strip(0, width), strip(width + gap, 2 * width + gap)],
            returns: vec![Strip::plane(board.layer("In1.Cu").unwrap())],
            floating: vec![],
            masked: true,
        };
        let coupling = solve(&stack, &section).unwrap().crosstalk(0, 1).unwrap();
        let over_ten_centimetres = (coupling.far * 0.1 / 50e-12).abs();
        assert!(
            coupling.near.abs() < 1e-4 && over_ten_centimetres < 1e-3,
            "{width}: {coupling:?}"
        );
    }
}

#[test]
fn findings_come_and_go_with_edits_as_on_a_board_checked_anew() {
    let (_files, board, settings) = layer_change(&track(4, "B.Cu", (25.0, 35.0), (40.0, 35.0), 0.2), 2);
    let mut board = board;
    board.signal_checks = Arc::new(SignalChecks {
        crosstalk: true,
        ..(*board.signal_checks).clone()
    });
    let mut checked = checked(&board, &settings);
    let kinds = |checked: &Checked| {
        let mut kinds: Vec<Kind> = checked
            .findings()
            .iter()
            .map(|f| f.kind)
            .filter(|k| matches!(k, Kind::ReferenceChange | Kind::Crosstalk))
            .collect();
        kinds.sort();
        kinds
    };
    assert_eq!(kinds(&checked), [Kind::ReferenceChange], "LOUD is 5 mm away");
    let mut mended = board.clone();
    let return_via = ecad_model::Via {
        at: ecad_model::Point::mm(22.0, 30.0),
        net: NetId(2),
        ..board.vias[0].clone()
    };
    Arc::make_mut(&mut mended.vias).push(return_via);
    assert!(checked.update(&mended, &Progress::default()));
    assert_eq!(kinds(&checked), []);
    let mut loud = mended.clone();
    let beside = ecad_model::Track {
        shape: ecad_model::TrackShape::Line {
            start: ecad_model::Point::mm(25.0, 30.4),
            end: ecad_model::Point::mm(40.0, 30.4),
        },
        net: NetId(4),
        ..board.tracks[1]
    };
    Arc::make_mut(&mut loud.tracks).push(beside);
    assert!(checked.update(&loud, &Progress::default()));
    let anew = Checked::new(Rules::new(&loud, &settings, no_text), &Progress::default()).unwrap();
    assert_eq!(kinds(&checked), [Kind::Crosstalk]);
    assert_eq!(checked.findings(), anew.findings());
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(kinds(&checked), [Kind::ReferenceChange]);
}

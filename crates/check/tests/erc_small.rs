//! The electrical checks one at a time, on sheets small enough to work out by hand.

use std::collections::BTreeMap;

use ecad_check::erc::{Finding, Kind, check};
use ecad_model::{CheckSettings, ErcSettings, Libraries, Library, Point, Severity};
use ecad_nets::Item;

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod small;
use small::{Placed, label, part, property, schematic, symbol, wire};

fn found(items: &[String], settings: &ErcSettings) -> Vec<Finding> {
    let (schematic, nets) = schematic(items);
    check(&schematic, &nets, settings, None, None)
}

fn kinds(items: &[String]) -> Vec<Kind> {
    let found = found(items, &ErcSettings::default());
    found.into_iter().map(|f| f.kind).collect()
}

fn no_connect((x, y): (f64, f64)) -> String {
    format!("(no_connect (at {x} {y}) (uuid \"n\"))")
}

/// Two parts with one pin each, 10.16 mm apart, and a wire between them.
fn joined(a: &str, b: &str) -> Vec<String> {
    let (left, right) = ((50.8, 50.8), (60.96, 50.8));
    vec![part(a, "U1", left), part(b, "U2", right), wire(left, right)]
}

#[test]
fn a_sound_net_has_no_findings() {
    assert_eq!(kinds(&joined("OUT", "IN")), []);
}

#[test]
fn pins_that_should_not_meet() {
    let found = found(&joined("OUT", "OUT"), &ErcSettings::default());
    let [one] = &found[..] else { panic!("{found:?}") };
    assert_eq!((one.kind, one.severity), (Kind::PinToPin, Severity::Error));
    assert_eq!(one.items, [(0, Item::Pin(0, 0)), (0, Item::Pin(1, 0))]);
    assert_eq!(one.at, Point::mm(50.8, 50.8));
}

#[test]
fn the_project_says_which_pins_may_meet() {
    let pins = Some(Box::new([[Severity::Ignore; 12]; 12]));
    let settings = ErcSettings {
        pins,
        ..Default::default()
    };
    assert_eq!(found(&joined("OUT", "OUT"), &settings), []);
}

#[test]
fn inputs_want_something_that_drives_them() {
    assert_eq!(kinds(&joined("IN", "IN")), [Kind::PinNotDriven]);
    assert_eq!(kinds(&joined("SUPPLIED", "R")).first(), Some(&Kind::PinNotConnected));
    assert!(kinds(&joined("SUPPLIED", "SUPPLIED")).contains(&Kind::PowerPinNotDriven));
}

#[test]
fn pins_join_something_or_are_marked() {
    let r = part("R", "R1", (50.8, 50.8));
    assert_eq!(kinds(std::slice::from_ref(&r)), [Kind::PinNotConnected; 2]);
    let marked = [r, no_connect((48.26, 50.8)), no_connect((53.34, 50.8))];
    assert_eq!(kinds(&marked), []);
    let mut wrong = joined("OUT", "IN");
    wrong.push(no_connect((50.8, 50.8)));
    assert_eq!(kinds(&wrong), [Kind::NoConnectConnected]);
    assert_eq!(kinds(&[no_connect((50.8, 50.8))]), [Kind::NoConnectDangling]);
}

#[test]
fn labels_and_wires_reach_something() {
    assert_eq!(kinds(&[label("label", "A", (50.8, 50.8))]), [Kind::LabelDangling]);
    let mut alike = joined("OUT", "IN");
    alike.push(label("label", "Clock", (55.88, 50.8)));
    alike.extend([part("OUT", "U3", (50.8, 76.2)), part("IN", "U4", (60.96, 76.2))]);
    alike.push(wire((50.8, 76.2), (60.96, 76.2)));
    alike.push(label("label", "CLOCK", (55.88, 76.2)));
    assert_eq!(kinds(&alike), [Kind::SimilarLabels]);
}

#[test]
fn ends_lie_on_the_grid_of_the_project() {
    let (a, b) = ((50.8, 50.8), (60.0, 50.8));
    let off = [part("OUT", "U1", a), part("IN", "U2", b), wire(a, b)];
    assert!(kinds(&off).iter().all(|k| *k == Kind::EndpointOffGrid));
    assert!(!kinds(&off).is_empty());
    let settings = ErcSettings {
        grid: 100_000,
        ..Default::default()
    };
    assert_eq!(found(&off, &settings), []);
}

#[test]
fn units_of_a_part_agree_and_are_all_there() {
    let unit = |unit, x, more| {
        let id = "TWO";
        let part = symbol(&Placed {
            id,
            reference: "U1",
            at: (x, 50.8),
            unit,
            more,
        });
        [part, no_connect((x, 50.8))].concat()
    };
    let missing = kinds(&[unit(1, 50.8, "")]);
    assert!(missing.contains(&Kind::MissingUnit), "{missing:?}");
    assert_eq!(kinds(&[unit(1, 50.8, ""), unit(2, 76.2, "")]), []);
    let other = property("Footprint", "L:B");
    let one = property("Footprint", "L:A");
    let differ = kinds(&[unit(1, 50.8, &one), unit(2, 76.2, &other)]);
    assert_eq!(differ, [Kind::DifferentUnitFootprint]);
    let twice = kinds(&[unit(1, 50.8, ""), unit(1, 76.2, ""), unit(2, 101.6, "")]);
    assert!(twice.contains(&Kind::DuplicateReference), "{twice:?}");
}

#[test]
fn the_project_can_ignore_and_accept() {
    let judged = |items: &[String], checks: CheckSettings| {
        let (mut schematic, nets) = schematic(items);
        schematic.check_settings = checks.into();
        check(&schematic, &nets, &ErcSettings::default(), None, None)
    };
    let (conflict, _) = schematic(&joined("OUT", "OUT"));
    let one = &found(&joined("OUT", "OUT"), &ErcSettings::default())[0];
    let accepted = CheckSettings {
        exclusions: vec![one.exclusion(&conflict)],
        ..Default::default()
    };
    let all = judged(&joined("OUT", "OUT"), accepted);
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].severity, all[0].accepted), (Severity::Excluded, Some(0)));
    for (severity, count) in [(Severity::Warning, 1), (Severity::Ignore, 0)] {
        let checks = CheckSettings {
            severities: [("pin_not_driven".into(), severity)].into(),
            ..Default::default()
        };
        let all = judged(&joined("IN", "IN"), checks);
        assert_eq!(all.len(), count);
        assert!(all.iter().all(|f| f.severity == severity));
    }
}

#[test]
fn symbols_are_as_their_library_has_them() {
    let (schematic, nets) = schematic(&joined("OUT", "IN"));
    let kinds = |libraries: &Libraries| {
        let found = check(&schematic, &nets, &ErcSettings::default(), Some(libraries), None);
        found.into_iter().map(|f| (f.kind, f.text)).collect::<Vec<_>>()
    };
    let mut libraries = Libraries::default();
    let none = kinds(&libraries);
    assert_eq!(none.len(), 2);
    assert!(none.iter().all(|f| f.0 == Kind::LibSymbolIssues), "{none:?}");
    // Nothing is said of a library that cannot be read.
    libraries.symbols.insert("".into(), Library::Unknown);
    assert_eq!(kinds(&libraries), []);
    // The sheet carries its own copies, so they stand in for the library.
    let copies = schematic.sheets[0].library.iter();
    let mut all: BTreeMap<_, _> = copies.map(|d| (d.id.clone(), (**d).clone())).collect();
    libraries.symbols.insert("".into(), Library::Read(all.clone()));
    assert_eq!(kinds(&libraries), []);
    let changed = all.get_mut("OUT").unwrap();
    changed.units[0].pins[0].at.x += 1_270_000;
    libraries.symbols.insert("".into(), Library::Read(all));
    let found = kinds(&libraries);
    assert!(matches!(found[..], [(Kind::LibSymbolMismatch, _)]), "{found:?}");
}

#[test]
fn a_diode_does_not_short_a_supply() {
    let (cathode, anode) = ((50.8, 50.8), (58.42, 50.8));
    let found = |supply, ground, name: &str| {
        let items = [
            part("TVS", "D1", (54.61, 50.8)),
            part("SUPPLIED", "U1", supply),
            label("label", name, supply),
            part("GND", "#PWR1", ground),
        ];
        let all = found(&items, &ErcSettings::default()).into_iter();
        let of_kind = all.filter(|one| one.kind == Kind::DiodeAcrossSupply);
        of_kind.map(|one| one.text).collect::<Vec<_>>()
    };
    assert_eq!(found(cathode, anode, "VIN"), [""; 0]);
    assert_eq!(
        found(anode, cathode, "VIN"),
        ["D1 conducts from /VIN to GND. Turn it round."]
    );
    // On a negative supply that is the right way round.
    assert_eq!(found(anode, cathode, "-12V"), [""; 0]);
}

#[test]
fn simulation_models_that_cant_be_read() {
    let model = |more: &str| {
        let fields = [
            property("Sim.Library", "parts.lib"),
            property("Sim.Name", "Q1"),
            more.to_owned(),
        ]
        .concat();
        vec![symbol(&Placed {
            id: "R",
            reference: "R1",
            at: (50.8, 50.8),
            unit: 1,
            more: &fields,
        })]
    };
    let folder = std::env::temp_dir().join(format!("erc-simulation-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("parts.lib"), ".model Q1 D is=1n\n").unwrap();
    let project = ecad_spice::Project {
        folder: folder.clone(),
        shared_symbols: None,
    };
    let texts = |items: &[String], wanted: Severity| {
        let (mut schematic, nets) = schematic(items);
        let severities = [("simulation_model_issue".into(), wanted)].into();
        schematic.check_settings = CheckSettings {
            severities,
            ..Default::default()
        }
        .into();
        let found = check(&schematic, &nets, &ErcSettings::default(), None, Some(&project));
        let found = found.into_iter().filter(|f| f.kind == Kind::SimulationModelIssue);
        found.map(|f| f.text).collect::<Vec<_>>()
    };
    assert_eq!(texts(&model(""), Severity::Warning), Vec::<String>::new());
    let wrong = model(&property("Sim.Pins", "1=nothing 2=-"));
    assert_eq!(
        texts(&wrong, Severity::Warning),
        ["R1: Sim.Pins names pin nothing, which the model hasn't got."]
    );
    assert_eq!(texts(&wrong, Severity::Ignore), Vec::<String>::new());
    std::fs::remove_file(folder.join("parts.lib")).unwrap();
    let missing = texts(&model(""), Severity::Warning);
    assert!(
        missing[0].starts_with("R1: Simulation library not found: "),
        "{missing:?}"
    );
    // A part with no model at all isn't reported, as in KiCad.
    assert_eq!(texts(&joined("OUT", "IN"), Severity::Warning), Vec::<String>::new());
}

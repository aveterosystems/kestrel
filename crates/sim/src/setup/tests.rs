//! Setups that are saved, and files that must be refused.

use ecad_model::Point;

use super::*;

#[test]
fn a_setup_survives_saving() {
    let pins = |net: &str| Pins {
        part: "U1".into(),
        net: net.into(),
        pads: vec!["3".into()],
    };
    let setup = Setup {
        sources: vec![Supply {
            name: "Buck".into(),
            volts: 3.3,
            from: pins("+3V3"),
            to: Some(pins("GND")),
            ..Default::default()
        }],
        loads: vec![Load {
            name: "CPU".into(),
            draws: Demand::Watts(4.5),
            from: pins("+3V3"),
            pin_ohms: Some(0.002),
            ..Default::default()
        }],
        cables: vec![Cable {
            part: "J1".into(),
            pads: vec!["2".into()],
            mm2: 2.5,
            bare: true,
            guessed: true,
            amps: Some(3.0),
        }],
        heatsinks: vec![
            Heatsink {
                part: "U1".into(),
                pad: Some(2.0),
                kind: SinkKind::Plates(PlateFins {
                    length: 40.0,
                    fins: 10,
                    run: FinRun::Across,
                    ..PlateFins::default()
                }),
            },
            Heatsink {
                part: "U2".into(),
                pad: None,
                kind: SinkKind::Rated(RatedSink {
                    to_air: 12.5,
                    at_rise: Some(50.0),
                }),
            },
        ],
        readings: vec![
            Reading {
                of: Measured::Top("U1".into()),
                celsius: 81.5,
                against: Some(Expected {
                    ambient_c: 25.0,
                    celsius: 77.0,
                    shares: [0.1, 0.0, 0.2, 0.0, 0.1, 0.2],
                }),
            },
            Reading {
                of: Measured::Spot {
                    layer: "F.Cu".into(),
                    at: Point::mm(4.0, 5.0),
                },
                celsius: 40.0,
                against: None,
            },
        ],
        necks: vec![Neck {
            name: "A".into(),
            net: "+3V3".into(),
            layer: "F.Cu".into(),
            ends: [Point::mm(1.0, 2.0), Point::mm(3.0, 2.0)],
        }],
        ..Default::default()
    };
    let text = setup.to_json();
    assert!(
        text.contains("\"version\": 1") && text.contains("\"watts\": 4.5"),
        "{text}"
    );
    assert_eq!(Setup::from_json(&text), Ok(setup));
    // An older program can still open what has no cables, readings or heatsinks.
    let plain = Setup::default().to_json();
    assert!(["cables", "readings", "heatsinks"].iter().all(|s| !plain.contains(s)));
}

#[test]
fn files_that_would_be_misread_are_refused() {
    for text in [r#"{"version": 2}"#, r#"{}"#, r#"{"version": 1, "sauces": []}"#, "{"] {
        assert!(Setup::from_json(text).is_err(), "{text}");
    }
    assert_eq!(Setup::from_json(r#"{"version": 1}"#), Ok(Setup::default()));
}

#[test]
fn a_figure_keeps_where_it_is_from() {
    let part = |name: &str, basis| PartHeat {
        part: name.into(),
        watts: 1.0,
        basis,
        ..Default::default()
    };
    let document = Basis::Document {
        title: "TPS54202 datasheet".into(),
        page: "5".into(),
        note: "a third of its peak".into(),
    };
    let mut setup = Setup {
        parts: vec![
            part("U1", Basis::default()),
            part("U2", document),
            part("U3", Basis::Assumed("half of its peak".into())),
            part("U4", Basis::Design),
            part("U5", Basis::User("measured".into())),
        ],
        ..Default::default()
    };
    let words: Vec<String> = setup.parts.iter().map(|p| p.basis.in_words()).collect();
    let expected = [
        "User",
        "TPS54202 datasheet, page 5: a third of its peak",
        "Assumed: half of its peak",
        "From the design",
        "User: measured",
    ];
    assert_eq!(words, expected);
    let text = setup.to_json();
    assert_eq!(Setup::from_json(&text), Ok(setup.clone()));
    // An older program opens a setup whose figures the user has only typed.
    setup.parts.truncate(1);
    assert!(!setup.to_json().contains("basis"));
}

#[test]
fn loads_go_to_a_board_and_back() {
    let mut setup = Setup::default();
    assert_eq!(setup.loads().text(), None);
    setup.air.ambient_c = 40.0;
    setup.loads.push(Load {
        name: "U1".into(),
        draws: Demand::Amps(0.5),
        basis: Basis::Assumed("typical".into()),
        ..Default::default()
    });
    let text = setup.loads().text();
    let mut other = Setup {
        air: setup.air.clone(),
        ..Default::default()
    };
    other.set_loads(Loads::read(text.as_deref()));
    assert_eq!(other, setup);
    assert_eq!(Loads::read(None), Loads::default());
    assert_eq!(Loads::read(Some("{")), Loads::default());
}

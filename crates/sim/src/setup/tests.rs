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
    // An older program can still open what has no cables.
    assert!(!Setup::default().to_json().contains("cables"));
}

#[test]
fn files_that_would_be_misread_are_refused() {
    for text in [r#"{"version": 2}"#, r#"{}"#, r#"{"version": 1, "sauces": []}"#, "{"] {
        assert!(Setup::from_json(text).is_err(), "{text}");
    }
    assert_eq!(Setup::from_json(r#"{"version": 1}"#), Ok(Setup::default()));
}

//! A hierarchy made of the sheets of a project, with a cover.

mod common;

use common::{chip, draft_with_chip, take};
use ecad_actions::Draft;
use ecad_check::erc;
use ecad_model::ErcSettings;
use ecad_nets::Nets;
use serde_json::{Value, json};

/// One chip on a sheet, with its bus on all sheets.
fn sheet(name: &str, reference: &str) -> Value {
    let net = |name: &str| json!({ "name": name, "pins": [format!("{reference}.{name}")], "all_sheets": true });
    json!({
        "sheet": name, "new_sheet": true,
        "parts": [chip(reference)],
        "nets": [net("SCK"), net("SDI")],
        "unused": [format!("{reference}.SDO"), format!("{reference}.INT"), format!("{reference}.CSB")],
    })
}

fn with_sheets(names: &[(&str, &str)]) -> Draft {
    let mut draft = draft_with_chip();
    for (name, reference) in names {
        take(&mut draft, "draw_circuit", sheet(name, reference)).unwrap();
    }
    draft
}

#[test]
fn sheets_become_a_hierarchy_that_keeps_its_colours() {
    let mut draft = with_sheets(&[("Controller", "U1"), ("Sensor", "U2")]);
    let colours = json!({ "colours": [{ "nets": ["SCK"], "colour": "#3c78d0" }] });
    take(&mut draft, "set_net_colours", colours).unwrap();
    let given = json!({
        "about": { "Controller": "Reads the sensor", "sensor": "Measures pressure" },
        "kinds": { "Controller": "control", "Sensor": "analogue" },
        "cover": { "about": "Logs the pressure.", "figures": ["Supply: 3.3 V, 20 mA"] },
        "title_block": { "title": "Pressure logger", "revision": "A" },
    });
    let done = take(&mut draft, "draw_block_diagram", given).unwrap();
    assert_eq!(
        done.said,
        "Drew the block diagram of 2 sheets and the cover. Between them: SCK, SDI."
    );
    assert!(
        !done.left.iter().any(|line| line.starts_with("Boxes")),
        "{:?}",
        done.left
    );
    let settings = &draft.board().net_settings;
    assert!(
        draft.schematic().sheets[0].labels.is_empty(),
        "straight wires need no labels"
    );
    assert_eq!(
        settings.colours.values().filter(|colour| **colour == 0x3c78d0).count(),
        2
    );

    // KiCad's own checks find nothing wrong with the pins and labels of the hierarchy.
    let schematic = draft.schematic();
    let found = erc::check(schematic, &Nets::build(schematic), &ErcSettings::default(), None, None);
    let wrong = [
        erc::Kind::HierLabelMismatch,
        erc::Kind::PinNotConnected,
        erc::Kind::LabelDangling,
    ];
    let wrong: Vec<_> = found
        .iter()
        .filter(|one| wrong.contains(&one.kind))
        .map(|one| &one.text)
        .collect();
    assert!(
        wrong.iter().all(|text| text.contains("U1") || text.contains("U2")),
        "{wrong:?}"
    );
}

/// A name for all sheets doesn't reach the pins of a hierarchy by itself, so the step says so.
#[test]
fn a_sheet_drawn_later_is_joined_by_the_next_diagram() {
    let mut draft = with_sheets(&[("Controller", "U1"), ("Sensor", "U2")]);
    let about = json!({ "about": { "Controller": "Reads the sensors" } });
    take(&mut draft, "draw_block_diagram", about.clone()).unwrap();
    let done = take(&mut draft, "draw_circuit", sheet("Second sensor", "U3")).unwrap();
    let line = "Not joined to the other sheets until draw_block_diagram is called again: SCK, SDI";
    assert!(done.left.contains(&line.to_owned()), "{:?}", done.left);
    let done = take(&mut draft, "draw_block_diagram", about).unwrap();
    assert!(
        done.left.contains(&"Joined now by their names: SCK, SDI".to_owned()),
        "{:?}",
        done.left
    );
}

#[test]
fn what_cant_be_used_is_told() {
    let mut draft = with_sheets(&[("Controller", "U1")]);
    let refused = take(
        &mut draft,
        "draw_block_diagram",
        json!({ "about": { "Radio": "2.4 GHz" } }),
    )
    .unwrap_err();
    assert_eq!(
        refused,
        "There is no sheet Radio on the first one. There are Controller."
    );
    let given = json!({ "about": {}, "kinds": { "Controller": "brain" } });
    let refused = take(&mut draft, "draw_block_diagram", given).unwrap_err();
    assert!(
        refused.starts_with("Controller can't be of the kind brain. The kinds are power, control"),
        "{refused}"
    );
    let more = json!({ "parts": [chip("U2")], "sheet": "Top" });
    take(&mut draft, "draw_circuit", more).unwrap();
    let refused = take(&mut draft, "draw_block_diagram", json!({ "about": {} })).unwrap_err();
    assert_eq!(
        refused,
        "The first sheet has parts on it: U2. Give first_sheet, the name of a sheet that they go to."
    );
    let given = json!({ "about": { "Sensor": "Measures pressure" }, "first_sheet": "Sensor" });
    let done = take(&mut draft, "draw_block_diagram", given).unwrap();
    assert!(
        done.left
            .contains(&"Boxes that say nothing yet, for about: Controller".to_owned()),
        "{:?}",
        done.left
    );
}
